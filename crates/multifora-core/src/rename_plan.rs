//! Общий план для предпросмотра и выполнения переименования.
//!
//! Вызывающая сторона задаёт сравнение путей и проверку наличия записи без перехода
//! по ссылке. Одни и те же правила действуют при предпросмотре и выполнении.

use std::{
    collections::{HashMap, HashSet},
    error::Error,
    fmt,
    hash::Hash,
    io,
    path::{Path, PathBuf},
};

use crate::rename::{validate_windows_name, WindowsNameError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameInput {
    pub source: PathBuf,
    pub folder: PathBuf,
    pub requested_name: String,
}

impl RenameInput {
    pub fn target(&self) -> PathBuf {
        self.folder.join(&self.requested_name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenameIssueKind {
    InvalidName(WindowsNameError),
    DuplicateTarget,
    ExistingTarget { in_batch: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameIssue {
    pub kind: RenameIssueKind,
    pub source: PathBuf,
    pub target: PathBuf,
}

impl RenameIssue {
    pub fn blocking(&self) -> bool {
        matches!(self.kind, RenameIssueKind::InvalidName(_))
    }

    pub fn message(&self) -> String {
        match self.kind {
            RenameIssueKind::InvalidName(error) => error.to_string(),
            RenameIssueKind::DuplicateTarget => "несколько файлов получат одинаковое имя".into(),
            RenameIssueKind::ExistingTarget { in_batch: true } => {
                "целевое имя занято другим файлом из пакета".into()
            }
            RenameIssueKind::ExistingTarget { in_batch: false } => {
                "целевой файл уже существует".into()
            }
        }
    }
}

/// Проверяет запрошенные имена и возвращает замечания для предпросмотра.
///
/// Для каждого входа сохраняет порядок замечаний. Неверное имя не передаётся
/// в функции сравнения и проверки целевых путей.
///
/// # Errors
///
/// Возвращает первую ошибку вычисления ключа или проверки наличия цели.
///
/// # Examples
///
/// ```
/// use std::path::PathBuf;
/// use multifora_core::rename_plan::{analyze_rename_plan, RenameInput, RenameIssueKind};
///
/// let request = RenameInput {
///     source: PathBuf::from("a.txt"),
///     folder: PathBuf::new(),
///     requested_name: "b.txt".into(),
/// };
/// let issues = analyze_rename_plan(&[request], |path| Ok(path.to_owned()), |_| Ok(true))?;
/// assert_eq!(issues[0].kind, RenameIssueKind::ExistingTarget { in_batch: false });
/// # Ok::<(), std::io::Error>(())
/// ```
pub fn analyze_rename_plan<K: Eq + Hash>(
    inputs: &[RenameInput],
    key: impl Fn(&Path) -> io::Result<K>,
    mut exists: impl FnMut(&Path) -> io::Result<bool>,
) -> io::Result<Vec<RenameIssue>> {
    let targets: Vec<_> = inputs.iter().map(RenameInput::target).collect();
    let target_keys: Vec<_> = inputs
        .iter()
        .zip(&targets)
        .map(
            |(input, target)| match validate_windows_name(&input.requested_name) {
                Ok(()) => key(target).map(Ok),
                Err(error) => Ok(Err(error)),
            },
        )
        .collect::<io::Result<_>>()?;
    let mut counts = HashMap::new();
    for target in target_keys.iter().filter_map(|target| target.as_ref().ok()) {
        *counts.entry(target).or_insert(0_usize) += 1;
    }
    let source_keys: Vec<_> = inputs
        .iter()
        .map(|input| key(&input.source))
        .collect::<io::Result<_>>()?;
    let sources: HashSet<_> = source_keys.iter().collect();
    let mut issues = Vec::new();
    for (((input, target), target_key), source_key) in inputs
        .iter()
        .zip(targets)
        .zip(&target_keys)
        .zip(&source_keys)
    {
        let issue = |kind| RenameIssue {
            kind,
            source: input.source.clone(),
            target: target.clone(),
        };
        let target_key = match target_key {
            Ok(key) => key,
            Err(error) => {
                issues.push(issue(RenameIssueKind::InvalidName(*error)));
                continue;
            }
        };
        if counts[target_key] > 1 {
            issues.push(issue(RenameIssueKind::DuplicateTarget));
        }
        if target_key != source_key && exists(&target)? {
            issues.push(issue(RenameIssueKind::ExistingTarget {
                in_batch: sources.contains(target_key),
            }));
        }
    }
    Ok(issues)
}

pub fn format_rename_plan_issues(issues: &[RenameIssue], limit: usize) -> String {
    if issues.is_empty() {
        return "Конфликты не обнаружены.".into();
    }
    let mut lines = vec![format!("Обнаружено конфликтов: {}.", issues.len())];
    lines.extend(issues.iter().take(limit).map(|issue| {
        let name = issue
            .target
            .file_name()
            .unwrap_or(issue.target.as_os_str())
            .to_string_lossy();
        format!("• {name} — {}", issue.message())
    }));
    if issues.len() > limit {
        lines.push(format!("• И ещё {}", issues.len() - limit));
    }
    lines.join("\n")
}

#[derive(Debug)]
pub enum RenamePlanError {
    DuplicateSource,
    InvalidName {
        name: String,
        reason: WindowsNameError,
    },
    NoFreeName(PathBuf),
    Io(io::Error),
}

impl fmt::Display for RenamePlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateSource => {
                f.write_str("Один файл добавлен в переименование несколько раз")
            }
            Self::InvalidName { name, reason } => {
                write!(f, "Недопустимое имя «{name}»: {reason}")
            }
            Self::NoFreeName(path) => {
                write!(f, "Не удалось найти свободное имя для {}", path.display())
            }
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl Error for RenamePlanError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidName { reason, .. } => Some(reason),
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for RenamePlanError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

fn split_name(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if !name[..dot].bytes().all(|b| b == b'.') => name.split_at(dot),
        _ => (name, ""),
    }
}

/// Назначает цели в порядке очереди. Занятый путь доступен только тогда,
/// когда соответствующий исходный объект перемещается. План не резервирует имена
/// на диске, поэтому исполнитель публикует файлы без перезаписи.
pub fn resolve_rename_targets<K: Eq + Hash>(
    inputs: &[RenameInput],
    key: impl Fn(&Path) -> io::Result<K>,
    mut exists: impl FnMut(&Path) -> io::Result<bool>,
) -> Result<Vec<PathBuf>, RenamePlanError> {
    let source_keys: Vec<_> = inputs
        .iter()
        .map(|input| key(&input.source))
        .collect::<io::Result<_>>()?;
    if source_keys.iter().collect::<HashSet<_>>().len() != source_keys.len() {
        return Err(RenamePlanError::DuplicateSource);
    }
    let mut requested = Vec::with_capacity(inputs.len());
    for input in inputs {
        validate_windows_name(&input.requested_name).map_err(|reason| {
            RenamePlanError::InvalidName {
                name: input.requested_name.clone(),
                reason,
            }
        })?;
        requested.push(input.target());
    }
    let target_keys: Vec<_> = requested
        .iter()
        .map(|target| key(target))
        .collect::<io::Result<_>>()?;
    let vacated: HashSet<_> = source_keys
        .iter()
        .zip(&target_keys)
        .filter(|(source, target)| source != target)
        .map(|(source, _)| source)
        .collect();
    let mut reserved = HashSet::new();
    let mut result = Vec::with_capacity(inputs.len());
    for ((input, own_key), (mut candidate, mut candidate_key)) in inputs
        .iter()
        .zip(&source_keys)
        .zip(requested.into_iter().zip(target_keys))
    {
        let (stem, extension) = split_name(&input.requested_name);
        let mut number = 0;
        loop {
            if !reserved.contains(&candidate_key)
                && (candidate_key == *own_key
                    || vacated.contains(&candidate_key)
                    || !exists(&candidate)?)
            {
                reserved.insert(candidate_key);
                result.push(candidate);
                break;
            }
            number += 1;
            if number > 10_000 {
                return Err(RenamePlanError::NoFreeName(input.target()));
            }
            let name = format!("{stem}_{number}{extension}");
            if validate_windows_name(&name).is_err() {
                return Err(RenamePlanError::NoFreeName(input.target()));
            }
            candidate = input.folder.join(name);
            candidate_key = key(&candidate)?;
        }
    }
    Ok(result)
}

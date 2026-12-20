//! Ключи сравнения вычисляются отдельно от физических путей, без перехода
//! по ссылкам. Цель может отсутствовать. Ошибки возвращаются до перемещения файлов.

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PathKey(OsString);

/// Преобразует путь в абсолютный, сохраняя написание имён.
pub fn absolute_path(path: &Path) -> io::Result<PathBuf> {
    if path.as_os_str().is_empty() {
        return std::env::current_dir();
    }
    if path.as_os_str().as_encoded_bytes().contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "path contains NUL",
        ));
    }
    let full = std::path::absolute(path)?;
    #[cfg(not(windows))]
    {
        use std::path::Component;
        let mut normalized = PathBuf::new();
        for part in full.components() {
            match part {
                Component::ParentDir => {
                    normalized.pop();
                }
                Component::CurDir => {}
                _ => normalized.push(part.as_os_str()),
            }
        }
        Ok(normalized)
    }
    #[cfg(windows)]
    {
        Ok(full)
    }
}

#[cfg(windows)]
fn encode(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().collect()
}

#[cfg(windows)]
fn prefix(value: &[u16], prefix: &str) -> bool {
    value
        .iter()
        .copied()
        .take(prefix.len())
        .eq(prefix.encode_utf16())
}

/// Обычное и длинное написание пути Windows обозначают один объект,
/// пока префикс длинного пути не меняет интерпретацию компонентов.
#[cfg(windows)]
fn strip_safe_verbatim(mut value: Vec<u16>) -> Vec<u16> {
    let unc = prefix(&value, r"\\?\UNC\") || prefix(&value, r"\\?\unc\");
    let start = if unc {
        8
    } else if prefix(&value, r"\\?\") && value.get(5) == Some(&58) && value.get(6) == Some(&92) {
        4
    } else {
        return value;
    };
    if value[start..].split(|unit| *unit == 92).any(|component| {
        component
            .last()
            .is_some_and(|last| *last == 32 || *last == 46)
            || component.contains(&47)
    }) {
        return value;
    }
    let keep = if unc { 2 } else { 0 };
    value.copy_within(start.., keep);
    value.truncate(value.len() - start + keep);
    value
}

/// Перед полной свёрткой регистра применяет инвариантное понижение регистра Windows.
#[cfg(windows)]
fn invariant_lower(value: &[u16]) -> io::Result<Vec<u16>> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LCMapStringEx(
            locale: *const u16,
            flags: u32,
            source: *const u16,
            length: i32,
            destination: *mut u16,
            capacity: i32,
            version: *const core::ffi::c_void,
            reserved: *mut core::ffi::c_void,
            sort_handle: isize,
        ) -> i32;
    }
    if value.is_empty() {
        return Ok(Vec::new());
    }
    let length = i32::try_from(value.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "path too long"))?;
    let locale = [0_u16];
    // SAFETY: имя локали оканчивается нулём, исходный буфер действителен и имеет явную длину.
    let capacity = unsafe {
        LCMapStringEx(
            locale.as_ptr(),
            0x100,
            value.as_ptr(),
            length,
            core::ptr::null_mut(),
            0,
            core::ptr::null(),
            core::ptr::null_mut(),
            0,
        )
    };
    if capacity == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut result = vec![0; capacity as usize];
    // SAFETY: для результата выделен отдельный буфер нужного размера.
    let written = unsafe {
        LCMapStringEx(
            locale.as_ptr(),
            0x100,
            value.as_ptr(),
            length,
            result.as_mut_ptr(),
            capacity,
            core::ptr::null(),
            core::ptr::null_mut(),
            0,
        )
    };
    if written == 0 {
        return Err(io::Error::last_os_error());
    }
    result.truncate(written as usize);
    Ok(result)
}

#[cfg(windows)]
fn fold_wide(value: &[u16]) -> Vec<u16> {
    let mut result = Vec::with_capacity(value.len());
    let mut buffer = String::new();
    for decoded in char::decode_utf16(value.iter().copied()) {
        match decoded {
            Ok(ch) if ch.is_ascii() => result.push(u16::from((ch as u8).to_ascii_lowercase())),
            Ok(ch) => {
                buffer.clear();
                multifora_core::unicode::push_casefold(ch, &mut buffer);
                result.extend(buffer.encode_utf16());
            }
            Err(error) => result.push(error.unpaired_surrogate()),
        }
    }
    result
}

/// Строит нечувствительный к регистру ключ очереди по компонентам пути.
/// Жёсткие ссылки и точки соединения не разрешаются. Ключ не подходит для проверки доступа.
pub fn normalized_path_key(path: &Path) -> io::Result<PathKey> {
    let full = absolute_path(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        let mut value = strip_safe_verbatim(encode(&full));
        for unit in &mut value {
            if *unit == 47 {
                *unit = 92;
            }
        }
        if value.iter().all(|&unit| unit <= 127) {
            for unit in &mut value {
                *unit = u16::from((*unit as u8).to_ascii_lowercase());
            }
            return Ok(PathKey(OsString::from_wide(&value)));
        }
        let lower = invariant_lower(&value)?;
        Ok(PathKey(OsString::from_wide(&fold_wide(&lower))))
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::{OsStrExt, OsStringExt};
        // Сохраняем некорректные байты UTF-8, чтобы разные имена не совпали.
        let mut result = Vec::new();
        let mut bytes = full.as_os_str().as_bytes();
        while !bytes.is_empty() {
            match std::str::from_utf8(bytes) {
                Ok(valid) => {
                    result.extend(multifora_core::unicode::casefold(valid).as_bytes());
                    break;
                }
                Err(error) => {
                    let n = error.valid_up_to();
                    let valid = std::str::from_utf8(&bytes[..n]).expect("validated UTF-8 prefix");
                    result.extend(multifora_core::unicode::casefold(valid).as_bytes());
                    let invalid = error.error_len().unwrap_or(bytes.len() - n);
                    result.extend(&bytes[n..n + invalid]);
                    bytes = &bytes[n + invalid..];
                }
            }
        }
        Ok(PathKey(OsString::from_vec(result)))
    }
    #[cfg(not(any(windows, unix)))]
    {
        let value = full
            .to_str()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "path is not Unicode"))?;
        Ok(PathKey(multifora_core::unicode::casefold(value).into()))
    }
}

/// Добавляет префикс длинного пути для функций Win32 без поддержки longPathAware.
/// Использует исходное написание абсолютного пути.
#[cfg(windows)]
pub(crate) fn wide_api_path(path: &Path) -> io::Result<Vec<u16>> {
    let full = absolute_path(path)?;
    let value = encode(&full);
    let mut result = if value.len() >= 248 && !prefix(&value, r"\\?\") && !prefix(&value, r"\\.\") {
        if prefix(&value, r"\\") {
            [
                r"\\?\UNC\".encode_utf16().collect::<Vec<_>>(),
                value[2..].to_vec(),
            ]
            .concat()
        } else {
            [r"\\?\".encode_utf16().collect::<Vec<_>>(), value].concat()
        }
    } else {
        value
    };
    result.push(0);
    Ok(result)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    // Проверяет удаление расширенного префикса Windows на месте только для безопасных компонентов пути.
    #[test]
    fn strips_verbatim_prefix_in_place_only_for_safe_components() {
        for (original, expected) in [
            (r"\\?\C:\Документы\отчёт.pdf", r"C:\Документы\отчёт.pdf"),
            (
                r"\\?\UNC\сервер\папка\отчёт.pdf",
                r"\\сервер\папка\отчёт.pdf",
            ),
            (r"\\?\unc\server\share\file.pdf", r"\\server\share\file.pdf"),
            (r"\\?\C:\папка.\отчёт.pdf", r"\\?\C:\папка.\отчёт.pdf"),
            (r"\\?\C:\папка \отчёт.pdf", r"\\?\C:\папка \отчёт.pdf"),
            (r"\\?\C:\папка/отчёт.pdf", r"\\?\C:\папка/отчёт.pdf"),
            (r"C:\папка\отчёт.pdf", r"C:\папка\отчёт.pdf"),
        ] {
            let path: Vec<u16> = original.encode_utf16().collect();
            let allocation = path.as_ptr();
            let normalized = strip_safe_verbatim(path);
            assert_eq!(
                normalized,
                expected.encode_utf16().collect::<Vec<_>>(),
                "{original}"
            );
            assert_eq!(normalized.as_ptr(), allocation, "{original}");
        }
    }

    // Проверяет согласованность ключей ASCII-путей с инвариантным сопоставлением регистра Windows.
    #[test]
    fn ascii_path_key_agrees_with_windows_invariant_mapping() {
        // Включаем префиксы, разделители и служебные символы ASCII, кроме NUL.
        let ascii: Vec<u16> = (1..=127).collect();
        let expected = fold_wide(&invariant_lower(&ascii).unwrap());
        let actual: Vec<_> = ascii
            .iter()
            .map(|&unit| u16::from((unit as u8).to_ascii_lowercase()))
            .collect();
        assert_eq!(actual, expected);
        assert_eq!(
            normalized_path_key(Path::new(r"C:\TEMP\Folder\REPORT.XLSX")).unwrap(),
            normalized_path_key(Path::new("c:/temp/folder/report.xlsx")).unwrap(),
        );
    }
}

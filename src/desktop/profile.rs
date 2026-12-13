use chrono::Local;
use serde_json::{Map, Value, json};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect};

const FILE: &str = "multifora_settings.json";
const CLEAR_KEYS: &[&str] = &["rename", "convert", "merge", "compress"];

pub(super) struct Profile {
    path: Option<PathBuf>,
    data: Value,
    can_write: bool,
}

impl Profile {
    pub fn theme(&self) -> super::appearance::Mode {
        super::appearance::Mode::from_setting(self.data["theme_mode"].as_str().unwrap_or_default())
    }

    pub fn set_theme(&mut self, theme: super::appearance::Mode) -> io::Result<()> {
        let previous = std::mem::replace(&mut self.data["theme_mode"], json!(theme.setting()));
        if let Err(error) = self.save() {
            self.data["theme_mode"] = previous;
            return Err(error);
        }
        Ok(())
    }

    pub fn flag(&self, key: &str) -> bool {
        self.data[key].as_bool().unwrap_or(false)
    }

    pub fn auto_clear_master(&self) -> bool {
        self.data["auto_clear_enabled"]
            .as_bool()
            .unwrap_or_else(|| {
                self.data["auto_clear_by_operation"]
                    .as_object()
                    .map_or_else(
                        || self.flag("auto_clear"),
                        |operations| {
                            operations
                                .values()
                                .any(|value| value.as_bool() == Some(true))
                        },
                    )
            })
    }

    pub fn auto_clear_operation(&self, key: &str) -> bool {
        self.data["auto_clear_by_operation"]
            .as_object()
            .map_or_else(
                || self.flag("auto_clear"),
                |operations| {
                    operations
                        .get(key)
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                },
            )
    }

    pub fn toggle_auto_clear(&mut self, key: Option<&str>) -> io::Result<()> {
        let previous = self.data.clone();
        let active = self.auto_clear_master();
        if let Some(key) = key {
            let mut operations = CLEAR_KEYS
                .iter()
                .map(|&key| (key.to_owned(), json!(self.auto_clear_operation(key))))
                .collect::<Map<_, _>>();
            operations.insert(key.to_owned(), json!(!self.auto_clear_operation(key)));
            self.data["auto_clear_by_operation"] = Value::Object(operations);
            self.data["auto_clear_enabled"] = json!(active);
        } else {
            self.data["auto_clear_enabled"] = json!(!active);
        }
        if let Err(error) = self.save() {
            self.data = previous;
            return Err(error);
        }
        Ok(())
    }

    pub fn remember_flag(&mut self, key: &str, enabled: bool) {
        self.data[key] = json!(enabled);
    }

    pub fn load() -> Self {
        let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
        let roaming = std::env::var_os("APPDATA").map(PathBuf::from).or_else(|| {
            home.as_ref()
                .map(|directory| directory.join("AppData/Roaming"))
        });
        let path = roaming
            .as_ref()
            .map(|directory| directory.join("Multifora").join(FILE));
        let mut data = json!({});
        let mut can_write = true;
        if let Some(path) = &path {
            match read(path) {
                Ok(settings) => data = settings,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    if let Some(roaming) = &roaming {
                        let candidates = [
                            Some(roaming.join("python/Multifora").join(FILE)),
                            Some(roaming.join(FILE)),
                            home.map(|directory| directory.join("Documents/Multifora").join(FILE)),
                        ];
                        let newest = candidates
                            .into_iter()
                            .flatten()
                            .filter_map(|path| {
                                let time = fs::metadata(&path).ok()?.modified().ok()?;
                                Some((time, read(&path).ok()?))
                            })
                            .max_by_key(|(time, _)| *time);
                        if let Some((_, settings)) = newest {
                            data = settings;
                        }
                    }
                }
                Err(_) => can_write = false,
            }
        }
        Self {
            path,
            data,
            can_write,
        }
    }

    pub fn operation(&self) -> usize {
        match self.data["operations_tab_id"].as_str() {
            Some("convert") => 1,
            Some("merge") => 2,
            Some("compress") => 3,
            Some("rename" | "home") => 0,
            _ => match self.data["operations_tab_index"].as_u64() {
                Some(1) => 1,
                Some(2) => 2,
                Some(3) => 3,
                _ => 0,
            },
        }
    }

    pub fn remember_operation(&mut self, index: usize) {
        self.data["operations_tab_id"] = json!(
            ["rename", "convert", "merge", "compress"]
                .get(index)
                .unwrap_or(&"rename")
        );
    }

    pub fn conversion_folder(&self) -> String {
        self.folder(
            "conversion_output_mode",
            "conversion_output_path",
            "подпапка",
        )
    }

    pub fn compression_folder(&self) -> String {
        self.folder(
            "image_compression_output_mode",
            "image_compression_output_path",
            "рядом",
        )
    }

    fn folder(&self, mode: &str, path: &str, default: &str) -> String {
        match self.data[mode].as_str() {
            Some("alongside") => "рядом",
            Some("replace") => "заменить",
            Some("custom") => self.data[path].as_str().unwrap_or(default),
            _ => default,
        }
        .to_owned()
    }

    pub fn remember_conversion(&mut self, value: &str) {
        self.remember_folder(
            "conversion_output_mode",
            "conversion_output_path",
            value,
            "source_subfolder",
        );
    }

    pub fn remember_compression(&mut self, value: &str) {
        self.remember_folder(
            "image_compression_output_mode",
            "image_compression_output_path",
            value,
            "alongside",
        );
    }

    fn remember_folder(&mut self, mode: &str, path: &str, value: &str, default: &str) {
        self.data[mode] = json!(match value.trim() {
            "" => default,
            "подпапка" if default == "source_subfolder" => "source_subfolder",
            "рядом" => "alongside",
            "заменить" if default == "alongside" => "replace",
            value => {
                self.data[path] = json!(value);
                "custom"
            }
        });
    }

    pub fn window(&self) -> Option<(i32, i32, i32, i32, bool)> {
        let [x, y] = pair(&self.data["window_pos"])?;
        let [width, height] = pair(&self.data["window_size"])?;
        let width = width.clamp(720, 8192);
        let height = height.clamp(460, 8192);
        let frame = RECT {
            left: x,
            top: y,
            right: x.checked_add(width)?,
            bottom: y.checked_add(height)?,
        };
        if unsafe { MonitorFromRect(&frame, MONITOR_DEFAULTTONULL) }.is_null() {
            return None;
        }
        Some((
            x,
            y,
            width,
            height,
            self.data["window_maximized"].as_bool().unwrap_or(false),
        ))
    }

    pub fn remember_window(&mut self, position: RECT, maximized: bool) {
        self.data["window_pos"] = json!([position.left, position.top]);
        self.data["window_size"] = json!([
            position.right - position.left,
            position.bottom - position.top
        ]);
        self.data["window_maximized"] = json!(maximized);
        // Qt-геометрия описывает старую позицию окна. При возврате читаются актуальные координаты.
        self.data.as_object_mut().unwrap().remove("window_geometry");
    }

    fn templates(&self) -> impl Iterator<Item = (&String, super::templates::Preset)> {
        self.data["custom_templates"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(name, template)| Some((name, super::templates::preset(template)?)))
    }

    pub fn template_names(&self) -> Vec<String> {
        self.templates().map(|(name, _)| name.clone()).collect()
    }

    pub fn template_at(&self, index: usize) -> Option<super::templates::Preset> {
        self.templates().nth(index).map(|(_, template)| template)
    }

    pub fn import_templates(&mut self, path: &Path) -> io::Result<usize> {
        const LIMIT: u64 = 2 * 1024 * 1024;
        let mut bytes = Vec::new();
        File::open(path)?.take(LIMIT + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > LIMIT {
            return Err(io::Error::other("Файл шаблонов слишком большой"));
        }
        let imported: Map<String, Value> = serde_json::from_slice(&bytes)?;
        let mut templates = self.data["custom_templates"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        let count = super::templates::merge(&mut templates, imported)?;
        self.commit_templates(templates)?;
        Ok(count)
    }

    pub fn export_templates(&self, path: &Path) -> io::Result<()> {
        let templates = self.data["custom_templates"]
            .as_object()
            .filter(|entries| !entries.is_empty())
            .ok_or_else(|| io::Error::other("В профиле нет шаблонов для экспорта"))?;
        write_atomic(path, &Value::Object(templates.clone()))
    }

    pub fn matching_template(&self, name: &str) -> Option<&str> {
        let name = name.trim().to_lowercase();
        self.data["custom_templates"]
            .as_object()?
            .keys()
            .find(|existing| existing.trim().to_lowercase() == name)
            .map(String::as_str)
    }

    pub fn store_template(
        &mut self,
        name: &str,
        mut entry: Value,
        replace: bool,
    ) -> io::Result<String> {
        let name = super::templates::name(name)?;
        let existing = self.matching_template(name);
        if !replace && existing.is_some() {
            return Err(io::Error::other("Шаблон с таким именем уже существует"));
        }
        let title = existing.unwrap_or(name).to_owned();
        let mut library = self.template_library();
        entry["created"] = library
            .get(&title)
            .and_then(|entry| entry.get("created"))
            .cloned()
            .unwrap_or_else(|| json!(Local::now().date_naive().to_string()));
        library.insert(title.clone(), entry);
        self.commit_templates(library)?;
        Ok(title)
    }

    pub fn rename_template(&mut self, source: &str, destination: &str) -> io::Result<String> {
        let destination = super::templates::name(destination)?;
        if self
            .matching_template(destination)
            .is_some_and(|existing| existing != source)
        {
            return Err(io::Error::other("Шаблон с таким именем уже существует"));
        }
        let mut library = self.template_library();
        let entry = library
            .remove(source)
            .ok_or_else(|| io::Error::other("Шаблон не найден"))?;
        library.insert(destination.to_owned(), entry);
        self.commit_templates(library)?;
        Ok(destination.to_owned())
    }

    pub fn remove_template(&mut self, name: &str) -> io::Result<()> {
        let mut library = self.template_library();
        library
            .remove(name)
            .ok_or_else(|| io::Error::other("Шаблон не найден"))?;
        self.commit_templates(library)
    }

    fn template_library(&self) -> Map<String, Value> {
        self.data["custom_templates"]
            .as_object()
            .cloned()
            .unwrap_or_default()
    }

    fn commit_templates(&mut self, templates: Map<String, Value>) -> io::Result<()> {
        let previous =
            std::mem::replace(&mut self.data["custom_templates"], Value::Object(templates));
        if let Err(error) = self.save() {
            self.data["custom_templates"] = previous;
            return Err(error);
        }
        Ok(())
    }

    pub fn save(&self) -> io::Result<()> {
        if !self.can_write {
            return Err(io::Error::other(
                "Исходный профиль недоступен или повреждён",
            ));
        }
        let path = self
            .path
            .as_deref()
            .ok_or_else(|| io::Error::other("Не найдена папка профиля"))?;
        write_atomic(path, &self.data)
    }

    pub fn log(&self, message: &str) {
        if let Some(directory) = self
            .path
            .as_deref()
            .and_then(Path::parent)
            .map(|p| p.join("logs"))
            && fs::create_dir_all(&directory).is_ok()
            && let Ok(mut log) = OpenOptions::new()
                .create(true)
                .append(true)
                .open(directory.join("multifora_logs.txt"))
        {
            let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S");
            let _ = writeln!(log, "[{timestamp}] [INFO] {message}");
        }
    }
}

fn write_atomic(path: &Path, data: &Value) -> io::Result<()> {
    let path = std::path::absolute(path)?;
    let folder = path
        .parent()
        .ok_or_else(|| io::Error::other("Не найдена папка назначения"))?;
    fs::create_dir_all(folder)?;
    let temporary = folder.join(format!(
        ".__multifora_settings_{}.tmp",
        uuid::Uuid::new_v4().simple()
    ));
    let result = (|| {
        let mut file = File::create_new(&temporary)?;
        serde_json::to_writer_pretty(&mut file, data)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

fn read(path: &Path) -> io::Result<Value> {
    let data: Value = serde_json::from_reader(File::open(path)?)?;
    if data.is_object() {
        Ok(data)
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Профиль должен содержать объект JSON",
        ))
    }
}

fn pair(value: &Value) -> Option<[i32; 2]> {
    let [first, second] = value.as_array()?.as_slice() else {
        return None;
    };
    Some([
        first.as_i64()?.try_into().ok()?,
        second.as_i64()?.try_into().ok()?,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_queue_preferences_and_named_templates_survive_profile_writes() {
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("build")
            .join(uuid::Uuid::new_v4().simple().to_string());
        let path = directory.join(FILE);
        let mut profile = Profile {
            path: Some(path.clone()),
            can_write: true,
            data: json!({"auto_clear": true, "unrelated": 17, "custom_templates": {
                "Архив": {"type": "Пользовательский шаблон", "data": {"template": "{name}"}, "created": "2025-01-03"}
            }}),
        };
        assert!(profile.auto_clear_master());
        assert!(profile.auto_clear_operation("rename"));
        profile.toggle_auto_clear(Some("rename")).unwrap();
        assert!(!profile.auto_clear_operation("rename"));
        assert!(profile.auto_clear_operation("convert"));
        let updated =
            json!({"type": "Пользовательский шаблон", "data": {"template": "{name:upper}"}});
        assert!(
            profile
                .store_template("архив", updated.clone(), false)
                .is_err()
        );
        assert_eq!(
            profile.store_template("архив", updated, true).unwrap(),
            "Архив"
        );
        assert_eq!(
            profile.rename_template("Архив", " Работа ").unwrap(),
            "Работа"
        );
        let stored = read(&path).unwrap();
        assert_eq!(
            stored["custom_templates"]["Работа"]["created"],
            "2025-01-03"
        );
        assert_eq!(stored["unrelated"], 17);
        profile.remove_template("Работа").unwrap();
        assert!(
            read(&path).unwrap()["custom_templates"]
                .as_object()
                .unwrap()
                .is_empty()
        );
        fs::remove_dir_all(directory).unwrap();
    }
}

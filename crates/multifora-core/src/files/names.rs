//! Разбор имени файла для очереди и операций.

/// Делит имя по последней точке и сохраняет точку в расширении.
/// Начальная точка имени `.gitignore` считается частью имени.
pub fn split_name(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if !name[..dot].bytes().all(|b| b == b'.') => name.split_at(dot),
        _ => (name, ""),
    }
}

//! Числовые версии стабильных выпусков приложения и движков.

pub(crate) fn version_key(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.split('.');
    let mut result = [0; 3];
    for number in &mut result {
        let part = parts.next()?;
        if !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        *number = part.parse().ok()?;
    }
    parts.next().is_none().then_some(result)
}

#[cfg(test)]
mod tests {
    use super::version_key;

    // Проверяет, что стабильная версия состоит из трёх числовых компонентов с цифрами ASCII.
    #[test]
    fn stable_release_versions_require_three_ascii_components() {
        assert_eq!(version_key("002.10.0"), Some([2, 10, 0]));
        assert_eq!(
            version_key("18446744073709551615.0.0"),
            Some([u64::MAX, 0, 0])
        );
        for invalid in [
            "1.2",
            "1.2.3.4",
            "1..3",
            "1.2.",
            "+1.2.3",
            "1.2.٣",
            "1.2.3-rc",
            "18446744073709551616.0.0",
        ] {
            assert_eq!(version_key(invalid), None, "{invalid}");
        }
    }
}

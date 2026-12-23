//! Регрессионный снимок нормализации архивных профилей.
use multifora_core::settings::normalize_settings;
use serde_json::{Map, Value};

// Проверяет результат нормализации архивных настроек в актуальной схеме.
#[test]
fn settings_match_archived_contract() {
    let mut hash = 0xcbf29ce484222325_u64;
    let mut count = 0;
    for line in include_str!("fixtures/settings-inputs.jsonl").lines() {
        let data: Map<String, Value> = serde_json::from_str(line).unwrap();
        let mut value = normalize_settings(&data).normalized_json();
        value.sort_all_objects();
        for byte in value.to_string().bytes().chain(*b"\n") {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
        count += 1;
    }
    assert_eq!(count, 22);
    assert_eq!(hash, 0x2de8eb22fddd9d19);
}

use multifora_core::settings::normalize_settings;
use serde_json::json;

// Проверяет чтение старого профиля и применение значений по умолчанию.
#[test]
fn legacy_profile_and_defaults() {
    let data = json!({
        "auto_clear": true, "operations_tab_index": 2,
        "window_size": [1024, 600], "main_splitter_sizes": [0, -4],
        "theme_mode": " DARK ", "window_pos": ["-١_٢", 13.9],
        "auto_update_engines": 1, "skip_copy_confirmations": "true",
        "file_list_view_state": {"sort_column": "2", "sort_order": "descending"}
    });
    let settings = normalize_settings(data.as_object().unwrap());
    assert!(settings.auto_clear_enabled);
    assert_eq!(settings.auto_clear_by_operation["rename"], true);
    assert_eq!(settings.operations_tab_label, "Объединение");
    assert_eq!(settings.operations_tab_index, Some(0));
    assert_eq!(settings.main_splitter_sizes, Some([1, 1]));
    assert_eq!(settings.window_pos, Some([-12, 13]));
    assert_eq!(settings.theme_mode, "dark");
    assert!(!settings.auto_update_engines);
    assert!(!settings.skip_copy_confirmations);
    assert_eq!(settings.sort_column, Some(2));
    assert!(settings.sort_descending);
}

#[test]
fn skipping_all_operation_confirmations_requires_opt_in() {
    let data = json!({
        "skip_copy_confirmations": true,
        "skip_confirmation_by_operation": {"convert": true, "compress": true, "merge": true}
    });
    let original = data.as_object().unwrap();
    let mut settings = normalize_settings(original);
    assert!(!settings.skip_operation_confirmations);
    settings.skip_operation_confirmations = true;
    let saved = settings.profile_json(original);
    assert_eq!(
        saved["skip_confirmation_by_operation"],
        original["skip_confirmation_by_operation"]
    );
    let mut reopened = normalize_settings(&saved);
    assert!(reopened.skip_operation_confirmations);
    reopened.skip_operation_confirmations = false;
    assert!(!normalize_settings(&reopened.profile_json(&saved)).skip_operation_confirmations);
}

// Проверяет сохранение неизвестных полей JSON и порядка шаблонов при чтении и записи.
#[test]
fn roundtrip_preserves_unknown_fields_and_template_order() {
    let data = json!({
        "operations_tab_id": "compress", "operations_tab_label": "Объединение",
        "future_field": {"value": 42}, "window_geometry": "01ff",
        "auto_check_updates": true,
        "custom_templates": {
            "First": {"type":"Добавить текст", "data":{"position":"start","text":"a"}},
            "Second": {"data":{"template":"{name}"}}
        },
        "file_list_view_state": {"sort_column": 1, "sort_order":"descending"},
        "window_size": [0, 1000]
    });
    let original = data.as_object().unwrap();
    let settings = normalize_settings(original);
    assert_eq!(settings.operations_tab_label, "compress");
    assert_eq!(settings.window_size, None);
    assert_eq!(settings.window_geometry.as_deref(), Some("01ff"));
    let saved = settings.profile_json(original);
    assert_eq!(saved["future_field"], original["future_field"]);
    assert!(!saved.contains_key("auto_check_updates"));
    assert_eq!(normalize_settings(&saved), settings);
    let names = saved["custom_templates"]
        .as_object()
        .unwrap()
        .keys()
        .collect::<Vec<_>>();
    assert_eq!(names, vec!["First", "Second"]);
}

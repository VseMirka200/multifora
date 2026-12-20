//! Регрессия по 239 архивным примерам шаблонов.
use jiff::civil::Date;
use multifora_core::templates::{
    parse_custom_template, Metadata, MetadataField, RenameRule, TemplateError,
};
use serde_json::{json, Value};

fn render(case: &Value) -> Result<String, TemplateError> {
    let name = case["name"].as_str().expect("name");
    let offset = case["offset"].as_u64().expect("offset") as usize;
    let today = Date::new(2026, 12, 3).unwrap();
    let mut metadata = Metadata::new();
    for field in [
        MetadataField::Created,
        MetadataField::Modified,
        MetadataField::FileDate,
        MetadataField::ExifDate,
        MetadataField::Width,
        MetadataField::Height,
        MetadataField::Parent,
        MetadataField::Size,
    ] {
        if let Some(value) = case["metadata"][field.id()].as_str() {
            metadata.insert(field, value.to_owned());
        }
    }
    if case["kind"] == "custom" {
        return parse_custom_template(case["pattern"].as_str().expect("pattern"))?
            .render_item(name, true, offset, today, &metadata);
    }
    RenameRule::from_data(
        case["rule"].as_str().expect("rule"),
        case["data"].as_object().expect("data"),
    )?
    .render(name, true, offset, today, &metadata)
}

// Проверяет соответствие шаблонов архивному эталону.
#[test]
fn templates_match_archived_contract() {
    let mut hash = 0xcbf29ce484222325_u64;
    let mut count = 0;
    for line in include_str!("fixtures/template-inputs.jsonl").lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        let result = match render(&case) {
            Ok(value) => json!({"value":value}),
            Err(_) => json!({"error":true}),
        };
        for byte in result.to_string().bytes().chain(*b"\n") {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
        count += 1;
    }
    assert_eq!(count, 239);
    assert_eq!(hash, 0x67d6a3d8c5383fa5);
}

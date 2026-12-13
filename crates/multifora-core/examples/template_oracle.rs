//! JSON line protocol used only for differential testing against Python.
use std::io::{self, BufRead, Write};

use chrono::NaiveDate;
use multifora_core::templates::{
    parse_custom_template, Metadata, MetadataField, RenameRule, TemplateError,
};
use serde_json::{json, Value};

fn render(case: &Value) -> Result<String, TemplateError> {
    let name = case["name"].as_str().expect("name");
    let offset = case["offset"].as_u64().expect("offset") as usize;
    let today = NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let case: Value = serde_json::from_str(&line?)?;
        let result = match render(&case) {
            Ok(value) => json!({"value":value}),
            Err(_) => json!({"error":true}),
        };
        writeln!(out, "{result}")?;
    }
    out.flush()?;
    Ok(())
}

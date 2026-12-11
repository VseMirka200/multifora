use chrono::{Local, NaiveDateTime};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufReader};
use std::path::Path;

pub fn for_template(
    path: &Path,
    template: &super::Template,
) -> io::Result<BTreeMap<String, String>> {
    let fields = template
        .metadata_fields()
        .collect::<std::collections::BTreeSet<_>>();
    let mut values = BTreeMap::new();
    if fields.contains("parent")
        && let Some(parent) = path.parent().and_then(Path::file_name)
    {
        values.insert("parent".to_owned(), parent.to_string_lossy().into_owned());
    }
    if fields.iter().all(|&field| field == "parent") {
        return Ok(values);
    }
    let metadata = fs::metadata(path)?;
    if fields.contains("size") {
        values.insert("size".to_owned(), metadata.len().to_string());
    }
    for (name, time) in [
        ("created", metadata.created()),
        ("modified", metadata.modified()),
        ("file_date", metadata.modified()),
    ] {
        if fields.contains(name)
            && let Ok(time) = time
        {
            let date: chrono::DateTime<Local> = time.into();
            values.insert(name.to_owned(), date.date_naive().to_string());
        }
    }
    if (fields.contains("width") || fields.contains("height"))
        && let Some((width, height)) = image::ImageReader::open(path)
            .ok()
            .and_then(|reader| reader.with_guessed_format().ok())
            .and_then(|reader| reader.into_dimensions().ok())
    {
        values.insert("width".to_owned(), width.to_string());
        values.insert("height".to_owned(), height.to_string());
    }
    if fields.contains("exif_date")
        && let Some(date) = exif_date(path)
    {
        values.insert("exif_date".to_owned(), date);
    }
    Ok(values)
}

fn exif_date(path: &Path) -> Option<String> {
    let file = File::open(path).ok()?;
    let metadata = exif::Reader::new()
        .read_from_container(&mut BufReader::new(file))
        .ok()?;
    for tag in [
        exif::Tag::DateTimeOriginal,
        exif::Tag::DateTimeDigitized,
        exif::Tag::DateTime,
    ] {
        if let Some(exif::Value::Ascii(parts)) = metadata
            .get_field(tag, exif::In::PRIMARY)
            .map(|field| &field.value)
            && let Some(date) = parts
                .first()
                .and_then(|date| std::str::from_utf8(date).ok())
            && let Ok(date) =
                NaiveDateTime::parse_from_str(date.trim_end_matches('\0'), "%Y:%m:%d %H:%M:%S")
        {
            return Some(date.date().to_string());
        }
    }
    None
}

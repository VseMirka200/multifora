//! Test protocol for comparing actual file metadata with the original reader.
use std::{
    collections::BTreeSet,
    io::{self, BufRead, Write},
    path::Path,
};

use multifora_core::templates::MetadataField::*;
use multifora_platform::metadata::RenameMetadataCache;
use serde_json::{Map, Value};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    let mut cache = RenameMetadataCache::default();
    let fields = BTreeSet::from([
        Parent, Size, Created, Modified, FileDate, Width, Height, ExifDate,
    ]);
    for line in io::stdin().lock().lines() {
        let case: Value = serde_json::from_str(&line?)?;
        let path = Path::new(case["path"].as_str().expect("path"));
        let is_file = case["is_file"].as_bool().expect("is_file");
        let values = cache.read(path, &fields, is_file);
        let object: Map<String, Value> = values
            .into_iter()
            .map(|(field, value)| (field.id().to_owned(), Value::from(value)))
            .collect();
        writeln!(out, "{}", Value::Object(object))?;
    }
    out.flush()?;
    Ok(())
}

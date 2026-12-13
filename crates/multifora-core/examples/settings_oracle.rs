use multifora_core::settings::normalize_settings;
use serde_json::{Map, Value};
use std::io::{self, BufRead};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for line in io::stdin().lock().lines() {
        let data: Map<String, Value> = serde_json::from_str(&line?)?;
        println!("{}", normalize_settings(&data).normalized_json());
    }
    Ok(())
}

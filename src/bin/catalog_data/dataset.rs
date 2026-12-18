use std::{fs::File, io::BufReader, path::Path};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Number;

use super::Result;

pub(super) const PROVINCES: &str = "provinces.json";
pub(super) const WARDS: &str = "wards.json";
pub(super) const V1_FILES: [&str; 3] = [PROVINCES, "districts.json", WARDS];

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct HistoricalUnit {
    pub(super) level: i16,
    code: String,
    name: String,
    full_name: String,
    #[serde(rename = "type")]
    unit_type: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub(super) parent_code: Option<String>,
    slug: String,
}

pub(super) fn read_rows<T: DeserializeOwned>(dir: &Path, file: &str) -> Result<Vec<T>> {
    let path = dir.join(file);
    let input = File::open(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let rows: Vec<T> = serde_json::from_reader(BufReader::new(input))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if rows.is_empty() {
        return Err(format!("{} cannot be empty", path.display()).into());
    }
    Ok(rows)
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CurrentProvince {
    pub(super) level: i16,
    code: String,
    name: String,
    full_name: String,
    #[serde(rename = "type")]
    unit_type: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub(super) parent_code: Option<String>,
    slug: String,
    reported_child_count: i32,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CurrentWard {
    pub(super) level: i16,
    code: String,
    name: String,
    full_name: String,
    #[serde(rename = "type")]
    unit_type: String,
    parent_code: String,
    slug: String,
    postal_code: String,
    area_km2: Number,
    #[serde(deserialize_with = "Option::deserialize")]
    reported_population: Option<i64>,
    source_citation: String,
}

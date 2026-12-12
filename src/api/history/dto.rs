use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LegacyQuery {
    pub code: Option<String>,
    pub q: Option<String>,
    pub dataset_version: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MappingQuery {
    pub from_code: Option<String>,
    pub to_code: Option<String>,
    pub dataset_version: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Deserialize, Serialize)]
pub(super) struct LegacyUnit {
    pub level: i16,
    pub code: String,
    #[serde(flatten)]
    pub labels: LegacyLabels,
}

#[derive(Deserialize, Serialize)]
pub(super) struct LegacyLabels {
    pub name: String,
    pub province_name: Option<String>,
    pub district_name: Option<String>,
    pub catalog_name: Option<String>,
    pub source_until_on: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub(super) struct Mapping {
    pub level: i16,
    pub from: Origin,
    pub to: Target,
    pub scope_text: String,
    pub source_until_on: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub(super) struct Origin {
    pub code: Option<String>,
    #[serde(flatten)]
    pub labels: LegacyLabels,
}

#[derive(Deserialize, Serialize)]
pub(super) struct Target {
    pub code: String,
    pub name: String,
}

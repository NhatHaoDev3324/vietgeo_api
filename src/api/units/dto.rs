use serde::{Deserialize, Serialize};

use super::model::UnitRow;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ListQuery {
    pub level: Option<i16>,
    pub parent_code: Option<String>,
    #[serde(rename = "type")]
    pub type_key: Option<String>,
    pub q: Option<String>,
    pub sort: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct NoQuery {}

#[derive(Serialize)]
pub(super) struct HistoricalUnit {
    pub code: String,
    pub name: String,
    pub full_name: String,
    #[serde(rename = "type")]
    pub type_key: String,
    pub slug: String,
}

impl From<UnitRow> for HistoricalUnit {
    fn from(
        UnitRow {
            code,
            name,
            full_name,
            type_key,
            slug,
        }: UnitRow,
    ) -> Self {
        Self {
            code,
            name,
            full_name,
            type_key,
            slug,
        }
    }
}

#[derive(Serialize)]
pub(super) struct CurrentUnit {
    pub code: String,
    pub name: String,
    pub full_name: String,
    #[serde(rename = "type")]
    pub type_key: String,
    pub slug: String,
}

impl From<UnitRow> for CurrentUnit {
    fn from(
        UnitRow {
            code,
            name,
            full_name,
            type_key,
            slug,
        }: UnitRow,
    ) -> Self {
        Self {
            code,
            name,
            full_name,
            type_key,
            slug,
        }
    }
}

#[derive(Serialize)]
pub(super) struct HistoricalProvince {
    #[serde(flatten)]
    pub unit: HistoricalUnit,
    pub districts: Vec<DistrictBranch>,
}

#[derive(Serialize)]
pub(super) struct DistrictBranch {
    #[serde(flatten)]
    pub unit: HistoricalUnit,
    pub wards: Vec<HistoricalUnit>,
}

#[derive(Serialize)]
pub(super) struct CurrentProvince {
    #[serde(flatten)]
    pub unit: CurrentUnit,
    pub wards: Vec<CurrentUnit>,
}

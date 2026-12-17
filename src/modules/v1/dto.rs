use serde::Serialize;

use crate::modules::catalog::model::UnitRow;

#[derive(Serialize)]
pub(super) struct Unit {
    code: String,
    name: String,
    full_name: String,
    #[serde(rename = "type")]
    type_label: String,
    slug: String,
}

impl From<UnitRow> for Unit {
    fn from(row: UnitRow) -> Self {
        Self {
            code: row.code,
            name: row.name,
            full_name: row.full_name,
            type_label: row.type_label,
            slug: row.slug,
        }
    }
}

#[derive(Serialize)]
pub(super) struct Province {
    #[serde(flatten)]
    pub unit: Unit,
    pub districts: Vec<District>,
}

#[derive(Serialize)]
pub(super) struct District {
    #[serde(flatten)]
    pub unit: Unit,
    pub wards: Vec<Unit>,
}

#[derive(Serialize)]
pub(super) struct Path {
    pub province: Unit,
    pub district: Unit,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ward: Option<Unit>,
}

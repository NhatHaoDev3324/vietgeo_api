use serde::Serialize;

use crate::modules::catalog::model::UnitRow;

#[derive(Serialize)]
pub(in crate::modules::catalog) struct Province {
    #[serde(flatten)]
    pub unit: UnitRow,
    pub districts: Vec<District>,
}

#[derive(Serialize)]
pub(in crate::modules::catalog) struct District {
    #[serde(flatten)]
    pub unit: UnitRow,
    pub wards: Vec<UnitRow>,
}

#[derive(Serialize)]
pub(in crate::modules::catalog) struct Path {
    pub province: UnitRow,
    pub district: UnitRow,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ward: Option<UnitRow>,
}

use serde::Serialize;

use crate::modules::catalog::model::UnitRow;

#[derive(Serialize)]
pub(in crate::modules::catalog) struct Province {
    #[serde(flatten)]
    pub unit: UnitRow,
    pub wards: Vec<UnitRow>,
}

#[derive(Serialize)]
pub(in crate::modules::catalog) struct Path {
    pub province: UnitRow,
    pub ward: UnitRow,
}

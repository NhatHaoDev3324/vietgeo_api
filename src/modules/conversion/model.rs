use serde::{Deserialize, Serialize};

use crate::modules::catalog::model::UnitRow;

#[derive(Clone, Copy)]
pub(super) enum Direction {
    OldToNew,
    NewToOld,
}

impl Direction {
    pub(super) fn source_catalog(self) -> i16 {
        match self {
            Self::OldToNew => 1,
            Self::NewToOld => 2,
        }
    }
}

#[derive(Deserialize, Serialize)]
pub(super) struct Address {
    province: UnitRow,
    #[serde(skip_serializing_if = "Option::is_none")]
    district: Option<UnitRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ward: Option<UnitRow>,
}

use axum::{
    Json,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};

use crate::modules::catalog::model::UnitRow;

pub(crate) const CONVERSION_STATUS_HEADER: &str = "x-conversion-status";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AddressRequest {
    pub province_code: Option<String>,
    pub district_code: Option<String>,
    pub ward_code: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CurrentAddressRequest {
    pub province_code: Option<String>,
    pub ward_code: Option<String>,
}

#[derive(Deserialize, Serialize)]
pub(super) struct Address {
    province: UnitRow,
    #[serde(skip_serializing_if = "Option::is_none")]
    district: Option<UnitRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ward: Option<UnitRow>,
}

pub(super) enum Status {
    Mapped,
    NoMapping,
    Incomplete,
}

impl Status {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Mapped => "mapped",
            Self::NoMapping => "no_mapping",
            Self::Incomplete => "incomplete",
        }
    }
}

/// Gateway response: bare array of target addresses, conversion status in header.
pub(super) struct Conversion {
    pub status: Status,
    pub targets: Vec<Address>,
}

impl IntoResponse for Conversion {
    fn into_response(self) -> Response {
        (
            [(CONVERSION_STATUS_HEADER, self.status.as_str())],
            Json(self.targets),
        )
            .into_response()
    }
}

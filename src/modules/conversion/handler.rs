use axum::extract::State;

use crate::{
    modules::{
        ApiState,
        catalog::{dto::LocaleQuery, query::parse_locale},
        extractors::{ApiJson, ApiQuery},
    },
    response::ApiError,
};

use super::{
    dto::{AddressRequest, Conversion, CurrentAddressRequest},
    model::Direction,
    service,
};

pub(super) async fn old_to_new(
    State(state): State<ApiState>,
    ApiQuery(query): ApiQuery<LocaleQuery>,
    ApiJson(body): ApiJson<AddressRequest>,
) -> Result<Conversion, ApiError> {
    let locale = parse_locale(query.local.as_deref())?;
    service::convert(&state.pool, Direction::OldToNew, body, locale).await
}

pub(super) async fn new_to_old(
    State(state): State<ApiState>,
    ApiQuery(query): ApiQuery<LocaleQuery>,
    ApiJson(body): ApiJson<CurrentAddressRequest>,
) -> Result<Conversion, ApiError> {
    let locale = parse_locale(query.local.as_deref())?;
    service::convert(
        &state.pool,
        Direction::NewToOld,
        AddressRequest {
            province_code: body.province_code,
            district_code: None,
            ward_code: body.ward_code,
        },
        locale,
    )
    .await
}

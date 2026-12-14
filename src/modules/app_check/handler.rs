use axum::extract::State;

use crate::{
    modules::ApiState,
    response::{ApiResponse, ApiResult},
};

use super::{dto::StatusResponse, model::Status, service};

pub(super) async fn index() -> ApiResponse<&'static str> {
    ApiResponse::success("VietGeo Api")
}

pub(super) async fn health() -> ApiResponse<StatusResponse> {
    ApiResponse::success(Status::Ok.into())
}

pub(super) async fn ready(State(state): State<ApiState>) -> ApiResult<StatusResponse> {
    Ok(ApiResponse::success(
        service::ready(&state.pool).await?.into(),
    ))
}

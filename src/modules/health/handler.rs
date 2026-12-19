use axum::extract::State;

use crate::{
    modules::ApiState,
    response::{ApiResponse, ApiResult},
};

use super::{
    dto::{Status, StatusResponse},
    service,
};

pub(super) async fn index() -> ApiResponse<&'static str> {
    ApiResponse::success("VietGeo Api")
}

pub(super) async fn health() -> ApiResponse<StatusResponse> {
    ApiResponse::success(Status::Ok.into())
}

pub(super) async fn ready(State(state): State<ApiState>) -> ApiResult<StatusResponse> {
    service::check_readiness(&state.pool).await?;
    Ok(ApiResponse::success(Status::Ready.into()))
}

use axum::{Json, extract::State, http::Method};

use crate::{
    modules::{
        ApiState,
        catalog::{
            cache::CatalogJson,
            dto::{ListQuery, NoQuery},
        },
        extractors::{ApiPath, ApiQuery},
    },
    response::ApiError,
};

use super::{dto::Unit, service};

pub(super) async fn tree(
    State(state): State<ApiState>,
    method: Method,
    ApiQuery(_): ApiQuery<NoQuery>,
) -> Result<CatalogJson, ApiError> {
    service::tree(&state, method == Method::GET).await
}

pub(super) async fn list<const LEVEL: i16>(
    State(state): State<ApiState>,
    method: Method,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> Result<CatalogJson, ApiError> {
    service::list(&state, &query, LEVEL, method == Method::GET).await
}

pub(super) async fn detail<const LEVEL: i16>(
    State(state): State<ApiState>,
    ApiPath(code): ApiPath<String>,
    ApiQuery(_): ApiQuery<NoQuery>,
) -> Result<Json<[Unit; 1]>, ApiError> {
    service::detail(&state, &code, LEVEL)
        .await
        .map(|unit| Json([unit]))
}

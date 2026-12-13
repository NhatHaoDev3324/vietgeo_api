use axum::{Json, extract::State, http::Method};

use crate::{
    api::ApiState,
    response::{ApiError, ApiPath, ApiQuery},
};

use super::{
    cache::CatalogJson,
    dto::{CurrentUnit, HistoricalUnit, ListQuery, NoQuery},
    service,
};

pub(super) async fn historical_tree(
    State(state): State<ApiState>,
    method: Method,
    ApiQuery(_): ApiQuery<NoQuery>,
) -> Result<CatalogJson, ApiError> {
    service::historical_tree(&state, method == Method::GET).await
}

pub(super) async fn historical_list<const LEVEL: i16>(
    State(state): State<ApiState>,
    method: Method,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> Result<CatalogJson, ApiError> {
    service::historical_list(&state, &query, LEVEL, method == Method::GET).await
}

pub(super) async fn historical_detail<const LEVEL: i16>(
    State(state): State<ApiState>,
    ApiPath(code): ApiPath<String>,
    ApiQuery(_): ApiQuery<NoQuery>,
) -> Result<Json<[HistoricalUnit; 1]>, ApiError> {
    service::historical_detail(&state, &code, LEVEL)
        .await
        .map(|unit| Json([unit]))
}

pub(super) async fn current_tree(
    State(state): State<ApiState>,
    method: Method,
    ApiQuery(_): ApiQuery<NoQuery>,
) -> Result<CatalogJson, ApiError> {
    service::current_tree(&state, method == Method::GET).await
}

pub(super) async fn current_list<const LEVEL: i16>(
    State(state): State<ApiState>,
    method: Method,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> Result<CatalogJson, ApiError> {
    service::current_list(&state, &query, LEVEL, method == Method::GET).await
}

pub(super) async fn current_detail<const LEVEL: i16>(
    State(state): State<ApiState>,
    ApiPath(code): ApiPath<String>,
    ApiQuery(_): ApiQuery<NoQuery>,
) -> Result<Json<[CurrentUnit; 1]>, ApiError> {
    service::current_detail(&state, &code, LEVEL)
        .await
        .map(|unit| Json([unit]))
}

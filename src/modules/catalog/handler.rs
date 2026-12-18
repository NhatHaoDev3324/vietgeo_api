use axum::{extract::State, http::Method};

use crate::{
    modules::{
        ApiState,
        extractors::{ApiPath, ApiQuery},
    },
    response::ApiError,
};

use super::{
    dto::{CatalogJson, ListQuery, LocaleQuery},
    model::Catalog,
    query::parse_locale,
    service,
};

pub(super) trait Version {
    const CATALOG: Catalog;
}

pub(super) enum V1 {}

impl Version for V1 {
    const CATALOG: Catalog = Catalog::Historical;
}

pub(super) enum V2 {}

impl Version for V2 {
    const CATALOG: Catalog = Catalog::Current;
}

pub(super) async fn tree<V: Version>(
    State(state): State<ApiState>,
    method: Method,
    ApiQuery(query): ApiQuery<LocaleQuery>,
) -> Result<CatalogJson, ApiError> {
    let locale = parse_locale(query.local.as_deref())?;
    service::tree(&state, V::CATALOG, method == Method::GET, locale).await
}

pub(super) async fn list<V: Version, const LEVEL: i16>(
    State(state): State<ApiState>,
    method: Method,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> Result<CatalogJson, ApiError> {
    service::list(&state, V::CATALOG, &query, LEVEL, method == Method::GET).await
}

pub(super) async fn detail<V: Version, const LEVEL: i16>(
    State(state): State<ApiState>,
    ApiPath(code): ApiPath<String>,
    ApiQuery(query): ApiQuery<LocaleQuery>,
) -> Result<CatalogJson, ApiError> {
    let locale = parse_locale(query.local.as_deref())?;
    service::detail(&state, V::CATALOG, &code, LEVEL, locale).await
}

pub(super) async fn path<V: Version, const LEVEL: i16>(
    State(state): State<ApiState>,
    ApiPath(code): ApiPath<String>,
    ApiQuery(query): ApiQuery<LocaleQuery>,
) -> Result<CatalogJson, ApiError> {
    let locale = parse_locale(query.local.as_deref())?;
    service::path(&state, V::CATALOG, &code, LEVEL, locale).await
}

use axum::{extract::State, http::Method, response::Response};

use crate::{
    modules::{
        ApiState,
        extractors::{AcceptEncoding, ApiPath, ApiQuery},
    },
    response::ApiError,
};

use super::{dto::LocaleQuery, model::Catalog, query::parse_locale, service};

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
    accept: AcceptEncoding,
) -> Result<Response, ApiError> {
    let locale = parse_locale(query.local.as_deref())?;
    let json = service::tree(&state, V::CATALOG, method == Method::GET, locale).await?;
    Ok(json.into_response_with(accept.0))
}

pub(super) async fn provinces<V: Version>(
    State(state): State<ApiState>,
    ApiQuery(query): ApiQuery<LocaleQuery>,
    accept: AcceptEncoding,
) -> Result<Response, ApiError> {
    let locale = parse_locale(query.local.as_deref())?;
    let json = service::provinces(&state, V::CATALOG, locale).await?;
    Ok(json.into_response_with(accept.0))
}

pub(super) async fn children<V: Version, const PARENT: i16, const CHILD: i16>(
    State(state): State<ApiState>,
    ApiPath(code): ApiPath<String>,
    ApiQuery(query): ApiQuery<LocaleQuery>,
    accept: AcceptEncoding,
) -> Result<Response, ApiError> {
    let locale = parse_locale(query.local.as_deref())?;
    let json = service::children(&state, V::CATALOG, &code, PARENT, CHILD, locale).await?;
    Ok(json.into_response_with(accept.0))
}

pub(super) async fn path<V: Version, const LEVEL: i16>(
    State(state): State<ApiState>,
    ApiPath(code): ApiPath<String>,
    ApiQuery(query): ApiQuery<LocaleQuery>,
    accept: AcceptEncoding,
) -> Result<Response, ApiError> {
    let locale = parse_locale(query.local.as_deref())?;
    let json = service::path(&state, V::CATALOG, &code, LEVEL, locale).await?;
    Ok(json.into_response_with(accept.0))
}

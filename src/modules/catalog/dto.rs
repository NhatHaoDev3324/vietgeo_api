use axum::{
    body::Bytes,
    http::header,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};

use crate::response::ApiError;

#[derive(Clone)]
pub(super) struct CatalogJson(Bytes);

impl CatalogJson {
    pub(super) fn encode(body: impl Serialize) -> Result<Self, ApiError> {
        serde_json::to_vec(&body)
            .map(|bytes| Self(bytes.into()))
            .map_err(|error| {
                tracing::error!(
                    target: "vietgeo_api::modules::catalog::cache",
                    %error,
                    "cannot encode catalog response",
                );
                ApiError::internal_server_error()
            })
    }

    pub(super) fn len(&self) -> usize {
        self.0.len()
    }
}

impl IntoResponse for CatalogJson {
    fn into_response(self) -> Response {
        ([(header::CONTENT_TYPE, "application/json")], self.0).into_response()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ListQuery {
    pub(super) parent_code: Option<String>,
    #[serde(rename = "type")]
    pub(super) type_key: Option<String>,
    pub(super) slug: Option<String>,
    pub(super) sort: Option<String>,
    pub(super) local: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::modules) struct LocaleQuery {
    pub(in crate::modules) local: Option<String>,
}

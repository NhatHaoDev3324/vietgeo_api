use std::{io::Write, sync::Arc, sync::OnceLock};

use axum::{
    body::Bytes,
    http::{HeaderValue, header},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};

use crate::response::ApiError;

#[derive(Clone)]
pub(super) struct CatalogJson {
    data: Arc<CatalogData>,
}

pub(super) struct CatalogData {
    plain: Bytes,
    gzip: OnceLock<Bytes>,
}

impl CatalogData {
    fn new(plain: Bytes) -> Arc<Self> {
        Arc::new(Self {
            plain,
            gzip: OnceLock::new(),
        })
    }

    fn gzip(&self) -> Option<&Bytes> {
        Some(self.gzip.get_or_init(|| gzip(&self.plain)))
    }
}

fn gzip(bytes: &[u8]) -> Bytes {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(bytes).expect("gzip write");
    Bytes::from(encoder.finish().expect("gzip finish"))
}

impl CatalogJson {
    pub(super) fn encode(body: impl Serialize) -> Result<Self, ApiError> {
        serde_json::to_vec(&body)
            .map(|bytes| Self {
                data: CatalogData::new(bytes.into()),
            })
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
        self.data.plain.len()
    }

    pub(super) fn into_response_with(self, accept_gzip: bool) -> Response {
        if accept_gzip && let Some(gzipped) = self.data.gzip() {
            let mut response = (
                [(header::CONTENT_TYPE, "application/json")],
                gzipped.clone(),
            )
                .into_response();
            response
                .headers_mut()
                .insert(header::CONTENT_ENCODING, HeaderValue::from_static("gzip"));
            response
                .headers_mut()
                .insert(header::CONTENT_LENGTH, HeaderValue::from(gzipped.len()));
            response
                .headers_mut()
                .insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
            return response;
        }
        let mut response = (
            [(header::CONTENT_TYPE, "application/json")],
            self.data.plain.clone(),
        )
            .into_response();
        response
            .headers_mut()
            .insert(header::VARY, HeaderValue::from_static("Accept-Encoding"));
        response
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::modules) struct LocaleQuery {
    pub(in crate::modules) local: Option<String>,
}

mod dto;
mod handler;
mod repository;
mod service;

use axum::{Router, routing::post};

use super::ApiState;

pub(crate) use dto::CONVERSION_STATUS_HEADER;

const OLD_TO_NEW: &str = "/api/cv/old-to-new";
const NEW_TO_OLD: &str = "/api/cv/new-to-old";

pub(crate) fn is_conversion_path(path: &str) -> bool {
    matches!(path, OLD_TO_NEW | NEW_TO_OLD)
}

pub(super) fn routes() -> Router<ApiState> {
    Router::new()
        .route(OLD_TO_NEW, post(handler::old_to_new))
        .route(NEW_TO_OLD, post(handler::new_to_old))
}

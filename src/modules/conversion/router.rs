use axum::{Router, routing::post};

use crate::modules::ApiState;

use super::handler;

const OLD_TO_NEW: &str = "/api/cv/old-to-new";
const NEW_TO_OLD: &str = "/api/cv/new-to-old";

pub(crate) fn is_conversion_path(path: &str) -> bool {
    matches!(path, OLD_TO_NEW | NEW_TO_OLD)
}

pub(in crate::modules) fn routes() -> Router<ApiState> {
    Router::new()
        .route(OLD_TO_NEW, post(handler::old_to_new))
        .route(NEW_TO_OLD, post(handler::new_to_old))
}

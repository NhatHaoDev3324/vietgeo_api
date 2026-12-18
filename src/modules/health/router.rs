use axum::{Router, routing::get};

use crate::modules::ApiState;

use super::handler;

pub(in crate::modules) fn routes() -> Router<ApiState> {
    Router::new()
        .route("/", get(handler::index))
        .route("/health", get(handler::health))
        .route("/ready", get(handler::ready))
}

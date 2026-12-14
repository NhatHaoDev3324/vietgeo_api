mod dto;
mod handler;
mod model;
mod repository;
mod service;

use axum::{Router, routing::get};

use super::ApiState;

pub(super) fn routes() -> Router<ApiState> {
    Router::new()
        .route("/", get(handler::index))
        .route("/health", get(handler::health))
        .route("/ready", get(handler::ready))
}

mod dto;
mod handler;
mod repository;
mod service;

use axum::{Router, routing::get};

use super::ApiState;

pub(super) fn routes() -> Router<ApiState> {
    Router::new()
        .route("/datasets", get(handler::list))
        .route("/datasets/current", get(handler::current))
        .route("/datasets/versions/{version}", get(handler::detail))
        .route(
            "/datasets/versions/{version}/changes",
            get(handler::changes),
        )
}

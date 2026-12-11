mod dto;
mod handler;
mod model;
mod repository;
mod service;

use axum::{Router, routing::get};

use super::ApiState;

pub(super) fn routes() -> Router<ApiState> {
    Router::new()
        .route("/administrative-units", get(handler::list))
        .route("/administrative-units/{code}", get(handler::detail))
        .route(
            "/administrative-units/{code}/children",
            get(handler::children),
        )
}

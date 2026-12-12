mod dto;
mod handler;
mod model;
mod repository;
mod service;

use axum::{Router, routing::get};

use super::ApiState;

pub(super) fn v2_routes() -> Router<ApiState> {
    Router::new()
        .route("/api/v2/", get(handler::tree))
        .route("/api/v2/p/", get(handler::provinces))
        .route("/api/v2/p/{code}", get(handler::province))
        .route("/api/v2/w/", get(handler::wards))
        .route("/api/v2/w/{code}", get(handler::ward))
}

pub(super) fn routes() -> Router<ApiState> {
    Router::new()
        .route("/administrative-units", get(handler::list))
        .route("/administrative-units/{code}", get(handler::detail))
        .route(
            "/administrative-units/{code}/children",
            get(handler::children),
        )
}

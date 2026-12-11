mod dto;
mod handler;
mod repository;
mod service;

use axum::{Router, routing::get};

use super::ApiState;

pub(super) fn routes() -> Router<ApiState> {
    Router::new()
        .route("/legacy-units", get(handler::legacy))
        .route("/mappings", get(handler::mappings))
}

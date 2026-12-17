mod dto;
mod handler;
mod model;
mod repository;
mod service;

use axum::{Router, routing::get};

use super::ApiState;
use model::{PROVINCE, WARD};

pub(super) fn routes() -> Router<ApiState> {
    Router::new()
        .route("/api/v2/", get(handler::tree))
        .route("/api/v2/p/", get(handler::list::<PROVINCE>))
        .route("/api/v2/p/{code}", get(handler::detail::<PROVINCE>))
        .route("/api/v2/w/", get(handler::list::<WARD>))
        .route("/api/v2/w/{code}", get(handler::detail::<WARD>))
        .route("/api/v2/w/{code}/path", get(handler::path::<WARD>))
}

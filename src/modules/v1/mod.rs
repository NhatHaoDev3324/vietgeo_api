mod dto;
mod handler;
mod model;
mod repository;
mod service;

use axum::{Router, routing::get};

use super::ApiState;
use model::{DISTRICT, PROVINCE, WARD};

pub(super) fn routes() -> Router<ApiState> {
    Router::new()
        .route("/api/v1/", get(handler::tree))
        .route("/api/v1/p/", get(handler::list::<PROVINCE>))
        .route("/api/v1/p/{code}", get(handler::detail::<PROVINCE>))
        .route("/api/v1/d/", get(handler::list::<DISTRICT>))
        .route("/api/v1/d/{code}", get(handler::detail::<DISTRICT>))
        .route("/api/v1/d/{code}/path", get(handler::path::<DISTRICT>))
        .route("/api/v1/w/", get(handler::list::<WARD>))
        .route("/api/v1/w/{code}", get(handler::detail::<WARD>))
        .route("/api/v1/w/{code}/path", get(handler::path::<WARD>))
}

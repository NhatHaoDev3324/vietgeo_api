mod cache;
mod dto;
mod handler;
mod model;
mod repository;
mod service;

use axum::{Router, routing::get};

use super::ApiState;

pub(super) use cache::CatalogCache;

pub(super) fn v1_routes() -> Router<ApiState> {
    Router::new()
        .route("/api/v1/", get(handler::historical_tree))
        .route("/api/v1/p/", get(handler::historical_list::<1>))
        .route("/api/v1/p/{code}", get(handler::historical_detail::<1>))
        .route("/api/v1/d/", get(handler::historical_list::<2>))
        .route("/api/v1/d/{code}", get(handler::historical_detail::<2>))
        .route("/api/v1/w/", get(handler::historical_list::<3>))
        .route("/api/v1/w/{code}", get(handler::historical_detail::<3>))
}

pub(super) fn v2_routes() -> Router<ApiState> {
    Router::new()
        .route("/api/v2/", get(handler::current_tree))
        .route("/api/v2/p/", get(handler::current_list::<1>))
        .route("/api/v2/p/{code}", get(handler::current_detail::<1>))
        .route("/api/v2/w/", get(handler::current_list::<2>))
        .route("/api/v2/w/{code}", get(handler::current_detail::<2>))
}

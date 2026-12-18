use axum::{Router, routing::get};

use crate::modules::ApiState;

use super::{
    handler::{self, V1, V2},
    model::{PROVINCE, V1_DISTRICT, V1_WARD, V2_WARD},
};

pub(in crate::modules) fn routes() -> Router<ApiState> {
    Router::new()
        .route("/api/v1/", get(handler::tree::<V1>))
        .route("/api/v1/p/", get(handler::list::<V1, PROVINCE>))
        .route("/api/v1/p/{code}", get(handler::detail::<V1, PROVINCE>))
        .route("/api/v1/d/", get(handler::list::<V1, V1_DISTRICT>))
        .route("/api/v1/d/{code}", get(handler::detail::<V1, V1_DISTRICT>))
        .route(
            "/api/v1/d/{code}/path",
            get(handler::path::<V1, V1_DISTRICT>),
        )
        .route("/api/v1/w/", get(handler::list::<V1, V1_WARD>))
        .route("/api/v1/w/{code}", get(handler::detail::<V1, V1_WARD>))
        .route("/api/v1/w/{code}/path", get(handler::path::<V1, V1_WARD>))
        .route("/api/v2/", get(handler::tree::<V2>))
        .route("/api/v2/p/", get(handler::list::<V2, PROVINCE>))
        .route("/api/v2/p/{code}", get(handler::detail::<V2, PROVINCE>))
        .route("/api/v2/w/", get(handler::list::<V2, V2_WARD>))
        .route("/api/v2/w/{code}", get(handler::detail::<V2, V2_WARD>))
        .route("/api/v2/w/{code}/path", get(handler::path::<V2, V2_WARD>))
}

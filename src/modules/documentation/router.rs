use axum::{Router, routing::get};

use super::handler;

pub(in crate::modules) fn routes() -> Router {
    Router::new()
        .route("/openapi.yaml", get(handler::openapi))
        .route("/docs", get(handler::docs))
        .route("/docs/", get(handler::docs))
        .route(
            "/docs/swagger-ui.css",
            get(|| async { handler::asset("swagger-ui.css") }),
        )
        .route(
            "/docs/swagger-ui-bundle.js",
            get(|| async { handler::asset("swagger-ui-bundle.js") }),
        )
        .route(
            "/docs/favicon-32x32.png",
            get(|| async { handler::asset("favicon-32x32.png") }),
        )
        .route("/docs/swagger-initializer.js", get(handler::initializer))
}

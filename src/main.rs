mod config;

use axum::Router;
use axum::routing::get;
use config::ENV;
use vietgeo_api::response::{ApiResponse};

#[tokio::main]
async fn main() {
    std::sync::LazyLock::force(&ENV);

    let app = Router::new().route("/", get(home));


    let listener = tokio::net::TcpListener::bind(format!("{}:{}", &ENV.app_host, &ENV.app_port))
        .await
        .unwrap();
    println!("Server is listening port {}", ENV.app_port);

    axum::serve(listener, app).await.unwrap();
}

async fn home() -> ApiResponse<&'static str> {
    ApiResponse::success("Hello Rust Backend!")
}

use std::{
    borrow::Cow,
    sync::{Arc, LazyLock},
};

use axum::{
    Router,
    body::Bytes,
    http::header,
    response::{Html, IntoResponse, Response},
    routing::get,
};
use utoipa_swagger_ui::{Config, serve};

use crate::response::ApiError;

const OPENAPI: &str = include_str!("../../docs/api/openapi.yaml");
const README: &str = include_str!("../../README.md");

fn data_license() -> &'static str {
    README
        .split_once("## Giấy phép dữ liệu")
        .and_then(|(_, section)| section.split_once("```text"))
        .and_then(|(_, block)| block.split_once("```"))
        .map(|(license, _)| license.trim())
        .expect("README must contain the data license block")
}
const DOCS_HTML: &str = r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>VietGeo API documentation</title>
  <link rel="icon" href="/docs/favicon-32x32.png">
  <link rel="stylesheet" href="/docs/swagger-ui.css">
  <script src="/docs/swagger-ui-bundle.js" defer></script>
  <script src="/docs/swagger-initializer.js" defer></script>
</head>
<body>
  <main id="swagger-ui"></main>
</body>
</html>
"#;
const INITIALIZER: &str = r##"SwaggerUIBundle({
  url: "/openapi.yaml",
  dom_id: "#swagger-ui",
  deepLinking: true,
  queryConfigEnabled: false,
  validatorUrl: null,
  presets: [SwaggerUIBundle.presets.apis],
  supportedSubmitMethods: ["get"]
});
"##;
// Swagger UI uses inline styles, but all scripts and API requests stay same-origin.
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
    img-src 'self' data:; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'";

pub(super) fn routes() -> Router<()> {
    Router::new()
        .route(
            "/openapi.yaml",
            get(|| async { ([(header::CONTENT_TYPE, "application/yaml")], OPENAPI) }),
        )
        .route(
            "/third-party-notices.txt",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
                    data_license(),
                )
            }),
        )
        .route("/docs", get(docs))
        .route("/docs/", get(docs))
        .route(
            "/docs/swagger-ui.css",
            get(|| async { asset("swagger-ui.css") }),
        )
        .route(
            "/docs/swagger-ui-bundle.js",
            get(|| async { asset("swagger-ui-bundle.js") }),
        )
        .route(
            "/docs/favicon-32x32.png",
            get(|| async { asset("favicon-32x32.png") }),
        )
        .route(
            "/docs/swagger-initializer.js",
            get(|| async { ([(header::CONTENT_TYPE, "text/javascript")], INITIALIZER) }),
        )
}

async fn docs() -> impl IntoResponse {
    ([(header::CONTENT_SECURITY_POLICY, CSP)], Html(DOCS_HTML))
}

fn asset(name: &str) -> Response {
    static CONFIG: LazyLock<Arc<Config<'static>>> = LazyLock::new(|| Arc::new(Config::default()));
    match serve(name, Arc::clone(&CONFIG)) {
        Ok(Some(file)) => {
            let bytes = match file.bytes {
                Cow::Borrowed(bytes) => Bytes::from_static(bytes),
                Cow::Owned(bytes) => Bytes::from(bytes),
            };
            ([(header::CONTENT_TYPE, file.content_type)], bytes).into_response()
        }
        // Only known vendored files are routed here. Do not expose asset errors.
        Ok(None) | Err(_) => ApiError::internal_server_error().into_response(),
    }
}

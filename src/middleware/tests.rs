use std::{
    future::{Future, pending},
    num::NonZeroU32,
    pin::{Pin, pin},
    task::{Context, Waker},
    time::Duration,
};

use axum::{
    body::{Body, Bytes, HttpBody, to_bytes},
    http::{HeaderValue, Method, StatusCode, header},
    routing::get,
};
use http_body_util::{BodyExt, Full};
use tokio::sync::Notify;
use tower::ServiceExt;

use crate::config::HttpConfig;
use crate::middleware::{
    apply,
    policy::{READY_IN_FLIGHT, REQUEST_ID},
};
use crate::response::ApiError;

const ORIGIN: &str = "https://example.org";

fn single_slot(router: axum::Router) -> axum::Router {
    apply(
        router,
        &HttpConfig {
            access_log: false,
            rate_limit: false,
            requests_per_second: NonZeroU32::MIN,
            burst: NonZeroU32::MIN,
            trusted_proxies: Vec::new(),
            cors_origins: vec![HeaderValue::from_static(ORIGIN)],
            request_timeout: Duration::from_secs(1),
            max_body_bytes: 32,
            max_in_flight: 1,
        },
    )
}

fn request(path: &str) -> axum::http::Request<Body> {
    axum::http::Request::builder()
        .uri(path)
        .header(header::ORIGIN, ORIGIN)
        .body(Body::empty())
        .unwrap()
}

fn poll_pending(future: Pin<&mut impl Future>) {
    assert!(
        future
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
}

fn assert_busy(response: &axum::http::Response<Body>) {
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    let headers = response.headers();
    assert_eq!(headers[header::RETRY_AFTER], "1");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(headers[header::ACCESS_CONTROL_ALLOW_ORIGIN], ORIGIN);
    assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert!(uuid::Uuid::parse_str(headers[REQUEST_ID].to_str().unwrap()).is_ok());
}

#[tokio::test]
async fn allows_post_preflight_only_for_conversion_routes() {
    let app = single_slot(axum::Router::new().route("/api/v1/", get(|| async { StatusCode::OK })));
    for (path, method, status, allowed) in [
        (
            "/api/cv/old-to-new",
            "POST",
            StatusCode::NO_CONTENT,
            Some("POST"),
        ),
        (
            "/api/cv/new-to-old",
            "POST",
            StatusCode::NO_CONTENT,
            Some("POST"),
        ),
        ("/api/v1/", "POST", StatusCode::METHOD_NOT_ALLOWED, None),
        ("/api/v1/", "GET", StatusCode::NO_CONTENT, Some("GET, HEAD")),
    ] {
        let mut request = request(path);
        *request.method_mut() = Method::OPTIONS;
        request.headers_mut().insert(
            header::ACCESS_CONTROL_REQUEST_METHOD,
            HeaderValue::from_static(method),
        );
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), status, "{path} {method}");
        assert_eq!(
            response
                .headers()
                .get(header::ACCESS_CONTROL_ALLOW_METHODS)
                .map(|value| value.to_str().unwrap()),
            allowed,
            "{path} {method}",
        );
    }
}

#[tokio::test(start_paused = true)]
async fn rejects_saturation_before_body_collection_and_releases_after_completion() {
    let release = std::sync::Arc::new(Notify::new());
    let latch = release.clone();
    let app = single_slot(
        axum::Router::new()
            .route(
                "/hold",
                get(move || async move {
                    latch.notified().await;
                    StatusCode::OK
                }),
            )
            .route("/data", get(|| async { StatusCode::OK })),
    );
    let mut held = pin!(app.clone().oneshot(request("/hold")));
    poll_pending(held.as_mut());

    let mut rejected = request("/data");
    *rejected.body_mut() = Body::new(
        Full::new(Bytes::from_static(b"x"))
            .map_frame::<_, Bytes>(|_| panic!("saturated request body was collected")),
    );
    let response = app.clone().oneshot(rejected).await.unwrap();
    assert_busy(&response);
    let bytes = to_bytes(response.into_body(), 1024).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["success"], false);
    assert_eq!(body["code"], "SERVER_BUSY");

    release.notify_one();
    assert_eq!(held.await.unwrap().status(), StatusCode::OK);
    let response = app.oneshot(request("/data")).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(!response.headers().contains_key(header::CACHE_CONTROL));
}

#[tokio::test(start_paused = true)]
async fn readiness_has_its_own_limit_and_liveness_bypasses_both() {
    let app = single_slot(
        axum::Router::new()
            .route("/hold", get(pending::<StatusCode>))
            .route("/data", get(|| async { StatusCode::OK }))
            .route("/ready", get(pending::<StatusCode>))
            .route("/health", get(|| async { StatusCode::OK })),
    );
    let mut ready_held = Vec::new();
    for _ in 0..READY_IN_FLIGHT {
        let mut ready = Box::pin(app.clone().oneshot(request("/ready")));
        poll_pending(ready.as_mut());
        ready_held.push(ready);
    }
    {
        let mut held = pin!(app.clone().oneshot(request("/hold")));
        poll_pending(held.as_mut());

        let response = app.clone().oneshot(request("/ready")).await.unwrap();
        assert_busy(&response);
        let response = app.clone().oneshot(request("/health")).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
    drop(ready_held);
    let response = app.oneshot(request("/data")).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn compresses_large_responses_when_gzip_is_accepted() {
    let app = single_slot(axum::Router::new().route(
        "/data",
        get(|| async {
            (
                [(header::CONTENT_TYPE, "application/json")],
                "x".repeat(1024),
            )
        }),
    ));
    let mut accepted = request("/data");
    accepted
        .headers_mut()
        .insert(header::ACCEPT_ENCODING, HeaderValue::from_static("gzip"));
    let response = app.clone().oneshot(accepted).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_ENCODING], "gzip");
    let body = to_bytes(response.into_body(), 4096).await.unwrap();
    assert_eq!(&body[..2], &[0x1f, 0x8b]);

    let response = app.oneshot(request("/data")).await.unwrap();
    assert!(!response.headers().contains_key(header::CONTENT_ENCODING));
}

#[tokio::test(start_paused = true)]
async fn timeout_releases_admission_permit() {
    let app = single_slot(
        axum::Router::new()
            .route("/hold", get(pending::<StatusCode>))
            .route("/data", get(|| async { StatusCode::OK })),
    );
    let mut held = pin!(app.clone().oneshot(request("/hold")));
    poll_pending(held.as_mut());
    assert_busy(&app.clone().oneshot(request("/data")).await.unwrap());

    let response = held.await.unwrap();
    assert_eq!(response.status(), StatusCode::GATEWAY_TIMEOUT);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let response = app.oneshot(request("/data")).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test(start_paused = true)]
async fn cancellation_releases_admission_permit() {
    let app = single_slot(
        axum::Router::new()
            .route("/hold", get(pending::<StatusCode>))
            .route("/data", get(|| async { StatusCode::OK })),
    );
    {
        let mut held = pin!(app.clone().oneshot(request("/hold")));
        poll_pending(held.as_mut());
        assert_busy(&app.clone().oneshot(request("/data")).await.unwrap());
    }
    let response = app.oneshot(request("/data")).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test(start_paused = true)]
async fn fallback_head_rejection_preserves_headers_without_a_body() {
    let app = single_slot(
        axum::Router::new()
            .route("/hold", get(pending::<StatusCode>))
            .fallback(|| async { ApiError::not_found() }),
    );
    let not_found = app.clone().oneshot(request("/absent")).await.unwrap();
    assert_eq!(not_found.status(), StatusCode::NOT_FOUND);
    assert_eq!(not_found.headers()[header::CACHE_CONTROL], "no-store");

    let mut held = pin!(app.clone().oneshot(request("/hold")));
    poll_pending(held.as_mut());
    let get_response = app.clone().oneshot(request("/absent")).await.unwrap();
    assert_busy(&get_response);

    let mut head = request("/absent");
    *head.method_mut() = Method::HEAD;
    let response = app.oneshot(head).await.unwrap();
    assert_busy(&response);
    assert_eq!(
        response.headers()[header::CONTENT_LENGTH],
        HeaderValue::from(get_response.body().size_hint().exact().unwrap()),
    );
    assert!(
        to_bytes(response.into_body(), 1024)
            .await
            .unwrap()
            .is_empty()
    );
}

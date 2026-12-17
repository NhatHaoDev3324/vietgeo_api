mod access_log;
mod client_ip;
mod cors;
mod rate_limit;

#[cfg(test)]
mod tests;

use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::Duration,
};

use axum::{
    Router,
    body::{Body, HttpBody},
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header},
    middleware::{Next, from_fn_with_state},
    response::{IntoResponse, Response},
};
use http_body_util::{BodyExt, LengthLimitError, Limited};
use ipnet::IpNet;
use tokio::sync::Semaphore;
use tower_http::compression::CompressionLayer;
use tracing::Instrument;
use uuid::Uuid;

use crate::{config::HttpConfig, response::ApiError};

use self::{
    access_log::AccessLog,
    client_ip::{canonical_proxy, client_ip},
    cors::Cors,
    rate_limit::RateLimiter,
};

const REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");

struct Policy {
    access_log: bool,
    rate_limit: Option<RateLimiter>,
    in_flight: Semaphore,
    ready_in_flight: Semaphore,
    trusted_proxies: Vec<IpNet>,
    cors_origins: Vec<HeaderValue>,
    request_timeout: Duration,
    max_body_bytes: usize,
}

pub(crate) fn apply(router: Router, config: &HttpConfig) -> Router {
    let policy = Policy {
        access_log: config.access_log,
        rate_limit: config
            .rate_limit
            .then(|| RateLimiter::new(config.requests_per_second, config.burst)),
        in_flight: Semaphore::new(config.max_in_flight),
        ready_in_flight: Semaphore::new(READY_IN_FLIGHT),
        trusted_proxies: config
            .trusted_proxies
            .iter()
            .copied()
            .map(canonical_proxy)
            .collect(),
        cors_origins: config.cors_origins.clone(),
        request_timeout: config.request_timeout,
        max_body_bytes: config.max_body_bytes,
    };
    router
        .layer(CompressionLayer::new())
        .layer(from_fn_with_state(Arc::new(policy), request_policy))
}

/// Cho phép vài probe `/ready` chạy đồng thời mà không mở đường cho bão probe.
const READY_IN_FLIGHT: usize = 4;

async fn request_policy(
    State(policy): State<Arc<Policy>>,
    mut request: Request,
    next: Next,
) -> Response {
    let access = policy.access_log.then(|| AccessLog::new(&request));
    let client = if policy.access_log || policy.rate_limit.is_some() {
        let peer = request
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .map(|peer| peer.0.ip());
        client_ip(peer, request.headers(), &policy.trusted_proxies)
    } else {
        None
    };

    let mut id_buffer = Uuid::encode_buffer();
    let id = Uuid::new_v4().hyphenated().encode_lower(&mut id_buffer);
    let request_id = HeaderValue::from_str(id).expect("UUID is valid ASCII");
    request.headers_mut().remove(REQUEST_ID);
    let span = tracing::info_span!(
        target: concat!(env!("CARGO_CRATE_NAME"), "::request"),
        "http.request",
        request_id = &*id,
    );

    async move {
        let cors = Cors::for_request(&policy.cors_origins, &request);
        let head = request.method() == Method::HEAD;
        let result = tokio::time::timeout(
            policy.request_timeout,
            dispatch(&policy, client, cors.is_preflight(), request, next),
        )
        .await;
        let mut response = result.unwrap_or_else(|_| ApiError::request_timeout().into_response());
        if head && !response.body().is_end_stream() {
            if let Some(length) = response.body().size_hint().exact() {
                response
                    .headers_mut()
                    .entry(header::CONTENT_LENGTH)
                    .or_insert_with(|| HeaderValue::from(length));
            }
            *response.body_mut() = Body::empty();
        }
        cors.apply(&mut response);
        let status = response.status();
        let headers = response.headers_mut();
        response_security_headers(headers);
        headers.insert(REQUEST_ID, request_id);
        if status.is_client_error() || status.is_server_error() {
            headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        }

        if let Some(access) = access {
            access.record(&response, client);
        }
        response
    }
    .instrument(span)
    .await
}

async fn dispatch(
    policy: &Policy,
    client: Option<IpAddr>,
    preflight: bool,
    mut request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path();
    if !matches!(path, "/health" | "/ready")
        && let Some(limiter) = &policy.rate_limit
        && let Err(delay) = limiter.check(client)
    {
        let mut response = ApiError::rate_limited().into_response();
        response
            .headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from(delay));
        return response;
    }

    let admission = match path {
        "/health" => Ok(None),
        "/ready" => policy.ready_in_flight.try_acquire().map(Some),
        _ => policy.in_flight.try_acquire().map(Some),
    };
    let Ok(_permit) = admission else {
        let mut response = ApiError::server_busy().into_response();
        response
            .headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
        return response;
    };

    if let Err(error) = enforce_body_limit(&mut request, policy.max_body_bytes).await {
        return error.into_response();
    }
    if preflight {
        return StatusCode::NO_CONTENT.into_response();
    }
    next.run(request).await
}

async fn enforce_body_limit(request: &mut Request, limit: usize) -> Result<(), ApiError> {
    let limit_u64 = limit as u64;
    let body = request.body();
    let declared = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    if body.size_hint().lower() > limit_u64 || declared.is_some_and(|size| size > limit_u64) {
        return Err(ApiError::payload_too_large());
    }
    if body.is_end_stream() {
        return Ok(());
    }

    let body = std::mem::replace(request.body_mut(), Body::empty());
    let collected = Limited::new(body, limit).collect().await.map_err(|error| {
        if error.is::<LengthLimitError>() {
            ApiError::payload_too_large()
        } else {
            ApiError::bad_request()
        }
    })?;
    *request.body_mut() = Body::new(collected);
    Ok(())
}

fn response_security_headers(headers: &mut HeaderMap) {
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers
        .entry(header::CONTENT_SECURITY_POLICY)
        .or_insert(HeaderValue::from_static(
            "default-src 'none'; frame-ancestors 'none'; base-uri 'none'",
        ));
}

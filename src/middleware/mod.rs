mod access_log;
mod client_ip;
mod cors;
mod policy;
mod rate_limit;

#[cfg(test)]
mod tests;

use std::sync::Arc;

use axum::{Router, middleware::from_fn_with_state};
use tower_http::compression::CompressionLayer;

use crate::config::HttpConfig;

use policy::{Policy, request_policy};

pub(crate) fn apply(router: Router, config: &HttpConfig) -> Router {
    router
        .layer(CompressionLayer::new())
        .layer(from_fn_with_state(
            Arc::new(Policy::new(config)),
            request_policy,
        ))
}

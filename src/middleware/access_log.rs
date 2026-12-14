use std::{net::IpAddr, time::Instant};

use axum::{
    extract::{MatchedPath, Request},
    http::{HeaderMap, header},
    response::Response,
};

const MAX_USER_AGENT_BYTES: usize = 256;

pub(super) struct AccessLog {
    started: Instant,
    method: &'static str,
    matched_path: Option<MatchedPath>,
    user_agent: &'static str,
}

impl AccessLog {
    pub(super) fn new(request: &Request) -> Self {
        let method = match request.method().as_str() {
            "GET" => "GET",
            "HEAD" => "HEAD",
            "OPTIONS" => "OPTIONS",
            "POST" => "POST",
            "PUT" => "PUT",
            "PATCH" => "PATCH",
            "DELETE" => "DELETE",
            "CONNECT" => "CONNECT",
            "TRACE" => "TRACE",
            _ => "OTHER",
        };
        Self {
            started: Instant::now(),
            method,
            matched_path: request.extensions().get::<MatchedPath>().cloned(),
            user_agent: user_agent_family(request.headers()),
        }
    }

    pub(super) fn record(self, response: &Response, client: Option<IpAddr>) {
        tracing::info!(
            target: concat!(env!("CARGO_CRATE_NAME"), "::access"),
            method = self.method,
            route = self.matched_path.as_ref().map_or("<unmatched>", MatchedPath::as_str),
            status = response.status().as_u16(),
            latency_ms = self.started.elapsed().as_secs_f64() * 1_000.0,
            client_ip = client.map(tracing::field::display),
            user_agent = self.user_agent,
            "HTTP request",
        );
    }
}

fn user_agent_family(headers: &HeaderMap) -> &'static str {
    let Some(value) = headers.get(header::USER_AGENT) else {
        return "none";
    };
    let bytes = value.as_bytes();
    let products = bytes[..bytes.len().min(MAX_USER_AGENT_BYTES)].split(u8::is_ascii_whitespace);
    const FAMILIES: &[(&[u8], &str)] = &[
        (b"Edg/", "Edge"),
        (b"OPR/", "Opera"),
        (b"Chrome/", "Chrome"),
        (b"Firefox/", "Firefox"),
        (b"Safari/", "Safari"),
        (b"curl/", "curl"),
        (b"Wget/", "Wget"),
        (b"python-requests/", "python-requests"),
        (b"PostmanRuntime/", "PostmanRuntime"),
    ];
    for &(prefix, family) in FAMILIES {
        if products.clone().any(|product| product.starts_with(prefix)) {
            return family;
        }
    }
    "other"
}

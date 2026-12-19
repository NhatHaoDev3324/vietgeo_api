use std::{num::NonZeroU32, time::Duration};

use axum::http::HeaderValue;
use ipnet::IpNet;

use crate::config::source::Values;

pub(crate) struct HttpConfig {
    pub access_log: bool,
    pub rate_limit: bool,
    pub requests_per_second: NonZeroU32,
    pub burst: NonZeroU32,
    pub trusted_proxies: Vec<IpNet>,
    pub cors_origins: Vec<HeaderValue>,
    pub request_timeout: Duration,
    pub max_body_bytes: usize,
    pub max_in_flight: usize,
}

impl HttpConfig {
    pub(super) fn load(values: &Values) -> Result<Self, &'static str> {
        fn list<T>(
            values: &Values,
            key: &'static str,
            parse: impl Fn(&str) -> Option<T>,
        ) -> Result<Vec<T>, &'static str> {
            let raw = values.get(key).unwrap_or_default();
            if raw.trim().is_empty() {
                return Ok(Vec::new());
            }
            raw.split(',')
                .map(|item| parse(item.trim()).ok_or(key))
                .collect()
        }

        let trusted_proxies = list(values, "TRUSTED_PROXY_CIDRS", |cidr| {
            let net: IpNet = cidr.parse().ok()?;
            let any_v4 = matches!(net, IpNet::V6(v6) if v6.prefix_len() == 96 && v6.network().to_ipv4_mapped().is_some());
            (net.prefix_len() != 0 && !any_v4).then_some(net)
        })?;
        let cors_origins = list(values, "CORS_ALLOWED_ORIGINS", |origin| {
            let parsed = url::Url::parse(origin).ok()?;
            let canonical = parsed.origin().ascii_serialization();
            if !matches!(parsed.scheme(), "http" | "https") || origin != canonical {
                return None;
            }
            HeaderValue::from_str(&canonical).ok()
        })?;
        let nonzero =
            |key, default, max| NonZeroU32::new(values.limit(key, default, 1, max)?).ok_or(key);
        Ok(Self {
            access_log: values.parse("ACCESS_LOG_ENABLED", true)?,
            rate_limit: values.parse("RATE_LIMIT_ENABLED", true)?,
            requests_per_second: nonzero("RATE_LIMIT_REQUESTS_PER_SECOND", 10, 100_000)?,
            burst: nonzero("RATE_LIMIT_BURST_SIZE", 20, 100_000)?,
            trusted_proxies,
            cors_origins,
            request_timeout: Duration::from_millis(
                values
                    .limit("HTTP_REQUEST_TIMEOUT_MS", 10_000, 10, 120_000)?
                    .into(),
            ),
            max_body_bytes: values.limit("HTTP_MAX_BODY_BYTES", 16_384, 1, 1_048_576)? as usize,
            max_in_flight: values.limit("HTTP_MAX_IN_FLIGHT", 128, 1, 4_096)? as usize,
        })
    }
}

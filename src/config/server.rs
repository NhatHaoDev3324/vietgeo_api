use std::{num::NonZeroU32, path::PathBuf, time::Duration};

use axum::http::HeaderValue;
use ipnet::IpNet;
use tracing::level_filters::LevelFilter;

use super::env::{Env, Values};

pub(crate) struct ServerConfig {
    pub env: Env,
    pub pool: PoolConfig,
    pub cache: CacheConfig,
    pub active_snapshot_ttl: Duration,
    pub log: LogConfig,
    pub http: HttpConfig,
}

pub(crate) struct PoolConfig {
    pub max_connections: u32,
    pub min_connections: u32,
    pub acquire_timeout: Duration,
    pub connect_timeout: Duration,
}

pub(crate) struct CacheConfig {
    pub url: Option<String>,
    pub namespace: String,
    pub connect_timeout: Duration,
    pub command_timeout: Duration,
    pub unit_ttl: u64,
    pub list_ttl: u64,
    pub lookup_ttl: u64,
    pub metadata_ttl: u64,
}

pub(crate) struct LogConfig {
    pub level: LevelFilter,
    pub directory: PathBuf,
    pub max_bytes: usize,
    pub max_files: usize,
    pub console: bool,
    pub file: bool,
}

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

impl ServerConfig {
    pub(crate) fn load() -> Result<Self, &'static str> {
        let values = Values::load()?;
        Ok(Self {
            env: Env::from_values(&values)?,
            pool: PoolConfig::load(&values)?,
            cache: CacheConfig::load(&values)?,
            active_snapshot_ttl: Duration::from_millis(
                values.limit("ACTIVE_SNAPSHOT_TTL_MS", 0, 0, 5_000)?.into(),
            ),
            log: LogConfig::load(&values)?,
            http: HttpConfig::load(&values)?,
        })
    }
}

impl PoolConfig {
    fn load(values: &Values) -> Result<Self, &'static str> {
        let max = values.limit("DATABASE_MAX_CONNECTIONS", 10, 1, 256)?;
        Ok(Self {
            max_connections: max,
            min_connections: values.limit("DATABASE_MIN_CONNECTIONS", max.min(2), 0, max)?,
            acquire_timeout: Duration::from_secs(
                values
                    .limit("DATABASE_ACQUIRE_TIMEOUT_SECONDS", 5, 1, 60)?
                    .into(),
            ),
            connect_timeout: Duration::from_secs(
                values
                    .limit("DATABASE_CONNECT_TIMEOUT_SECONDS", 5, 1, 60)?
                    .into(),
            ),
        })
    }
}

impl CacheConfig {
    fn load(values: &Values) -> Result<Self, &'static str> {
        let namespace = values
            .get("REDIS_KEY_PREFIX")
            .unwrap_or_else(|| "vietgeo".into());
        if namespace.is_empty()
            || namespace.len() > 48
            || !namespace
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err("REDIS_KEY_PREFIX");
        }
        let url = if values.parse("REDIS_CACHE_ENABLED", true)? {
            let url = values
                .get("REDIS_URL")
                .unwrap_or_else(|| "redis://127.0.0.1:6379/0".into());
            if !matches!(url.split_once("://"), Some(("redis" | "rediss", rest)) if !rest.is_empty())
            {
                return Err("REDIS_URL");
            }
            Some(url)
        } else {
            None
        };
        let ttl = |key, default| values.limit(key, default, 1, 86_400).map(u64::from);
        let milliseconds = |key, default| {
            values
                .limit(key, default, 1, 5_000)
                .map(|n| Duration::from_millis(n.into()))
        };
        Ok(Self {
            url,
            namespace,
            connect_timeout: milliseconds("REDIS_CONNECT_TIMEOUT_MS", 250)?,
            command_timeout: milliseconds("REDIS_COMMAND_TIMEOUT_MS", 100)?,
            unit_ttl: ttl("REDIS_UNIT_TTL_SECONDS", 3_600)?,
            list_ttl: ttl("REDIS_LIST_TTL_SECONDS", 1_800)?,
            lookup_ttl: ttl("REDIS_LOOKUP_TTL_SECONDS", 300)?,
            metadata_ttl: ttl("REDIS_METADATA_TTL_SECONDS", 300)?,
        })
    }
}

impl LogConfig {
    fn load(values: &Values) -> Result<Self, &'static str> {
        let level = values.parse("LOG_LEVEL", LevelFilter::INFO)?;
        if level == LevelFilter::OFF {
            return Err("LOG_LEVEL");
        }
        let console = values.parse("LOG_CONSOLE_ENABLED", true)?;
        let file = values.parse("LOG_FILE_ENABLED", true)?;
        if !console && !file {
            return Err("enable LOG_CONSOLE_ENABLED or LOG_FILE_ENABLED");
        }
        let directory = values.get("LOG_DIRECTORY").unwrap_or_else(|| "logs".into());
        if directory.trim().is_empty() {
            return Err("LOG_DIRECTORY");
        }
        Ok(Self {
            level,
            directory: directory.into(),
            max_bytes: values.limit("LOG_MAX_SIZE_MB", 10, 1, 100)? as usize * 1024 * 1024,
            max_files: values.limit("LOG_MAX_FILES", 10, 2, 100)? as usize,
            console,
            file,
        })
    }
}

impl HttpConfig {
    fn load(values: &Values) -> Result<Self, &'static str> {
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
            // Reject both literal and IPv4-mapped default routes.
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

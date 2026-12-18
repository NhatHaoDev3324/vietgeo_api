use std::time::Duration;

use crate::config::{app::Env, http::HttpConfig, log::LogConfig, pool::PoolConfig};

pub(crate) struct ServerConfig {
    pub env: Env,
    pub pool: PoolConfig,
    pub cache_ttl: Duration,
    pub cache_refresh_interval: Duration,
    pub log: LogConfig,
    pub http: HttpConfig,
}

impl ServerConfig {
    pub(crate) fn load() -> Result<Self, &'static str> {
        let values = crate::config::source::Values::load()?;
        Ok(Self {
            env: Env::from_values(&values)?,
            pool: PoolConfig::load(&values)?,
            cache_ttl: Duration::from_secs(
                values
                    .limit("CATALOG_CACHE_TTL_SECONDS", 300, 0, 86_400)?
                    .into(),
            ),
            cache_refresh_interval: Duration::from_millis(
                values
                    .limit("CATALOG_REFRESH_INTERVAL_MS", 1_000, 0, 86_400_000)?
                    .into(),
            ),
            log: LogConfig::load(&values)?,
            http: HttpConfig::load(&values)?,
        })
    }
}

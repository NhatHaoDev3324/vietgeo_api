use std::time::Duration;

use crate::config::source::Values;

pub(crate) struct PoolConfig {
    pub max_connections: u32,
    pub min_connections: u32,
    pub acquire_timeout: Duration,
    pub connect_timeout: Duration,
}

impl PoolConfig {
    pub(super) fn load(values: &Values) -> Result<Self, &'static str> {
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

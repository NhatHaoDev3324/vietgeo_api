use crate::config::{DatabaseConfig, PoolConfig};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{ConnectOptions, PgConnection, PgPool};
use std::{fmt, time::Duration};

const CONNECTION_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub enum DatabaseError {
    InvalidUrl,
    Timeout,
    ConnectionFailed,
}

impl fmt::Display for DatabaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidUrl => "invalid DATABASE_URL",
            Self::Timeout => "PostgreSQL connection timed out",
            Self::ConnectionFailed => "PostgreSQL connection failed",
        })
    }
}

impl std::error::Error for DatabaseError {}

fn options(config: &DatabaseConfig) -> Result<PgConnectOptions, DatabaseError> {
    let options: PgConnectOptions = config.url.parse().map_err(|_| DatabaseError::InvalidUrl)?;
    Ok(options.disable_statement_logging())
}

pub(crate) async fn connect_pool(
    config: &DatabaseConfig,
    settings: &PoolConfig,
) -> Result<PgPool, DatabaseError> {
    let connect = PgPoolOptions::new()
        .max_connections(settings.max_connections)
        .min_connections(settings.min_connections)
        .acquire_timeout(settings.acquire_timeout)
        .acquire_time_level("trace".parse().expect("valid static log level"))
        .connect_with(options(config)?);
    tokio::time::timeout(settings.connect_timeout, connect)
        .await
        .map_err(|_| DatabaseError::Timeout)?
        .map_err(|error| match error {
            sqlx::Error::PoolTimedOut => DatabaseError::Timeout,
            _ => DatabaseError::ConnectionFailed,
        })
}

pub async fn connect_session(config: &DatabaseConfig) -> Result<PgConnection, DatabaseError> {
    tokio::time::timeout(CONNECTION_TIMEOUT, options(config)?.connect())
        .await
        .map_err(|_| DatabaseError::Timeout)?
        .map_err(|_| DatabaseError::ConnectionFailed)
}

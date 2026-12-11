use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use redis::{AsyncConnectionConfig, Client, RedisError, aio::MultiplexedConnection};

const RETRY_AFTER: Duration = Duration::from_secs(2);

pub(super) struct Redis {
    client: Client,
    options: AsyncConnectionConfig,
    state: Mutex<State>,
    reconnect: tokio::sync::Mutex<()>,
}

struct State {
    connection: Option<Connection>,
    generation: u64,
    retry_after: Instant,
}

#[derive(Clone)]
pub(super) struct Connection {
    pub handle: MultiplexedConnection,
    generation: u64,
}

impl Redis {
    pub(super) fn new(
        url: &str,
        connect_timeout: Duration,
        command_timeout: Duration,
    ) -> Result<Self, &'static str> {
        Ok(Self {
            client: Client::open(url).map_err(|_| "invalid REDIS_URL")?,
            options: AsyncConnectionConfig::new()
                .set_connection_timeout(connect_timeout)
                .set_response_timeout(command_timeout),
            state: Mutex::new(State {
                connection: None,
                generation: 0,
                retry_after: Instant::now(),
            }),
            reconnect: tokio::sync::Mutex::new(()),
        })
    }

    pub(super) async fn connection(&self) -> Option<Connection> {
        {
            let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            if state.connection.is_some() || state.retry_after > Instant::now() {
                return state.connection.clone();
            }
        }
        // Only one caller attempts a reconnect. Other requests fall back immediately.
        let _reconnect = self.reconnect.try_lock().ok()?;
        {
            let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            if state.connection.is_some() || state.retry_after > Instant::now() {
                return state.connection.clone();
            }
        }
        let result = self.open().await;
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        match result {
            Ok(handle) => {
                state.generation += 1;
                state.connection = Some(Connection {
                    handle,
                    generation: state.generation,
                });
                tracing::info!("Redis cache connected");
                state.connection.clone()
            }
            Err(error) => {
                state.retry_after = Instant::now() + RETRY_AFTER;
                tracing::warn!(kind = ?error.kind(), "Redis cache unavailable; using PostgreSQL");
                None
            }
        }
    }

    async fn open(&self) -> Result<MultiplexedConnection, RedisError> {
        let mut conn = self
            .client
            .get_multiplexed_async_connection_with_config(&self.options)
            .await?;
        redis::cmd("PING").query_async::<()>(&mut conn).await?;
        Ok(conn)
    }

    pub(super) fn failed(
        &self,
        connection: &Connection,
        command: &'static str,
        error: &RedisError,
    ) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if state.generation == connection.generation && state.connection.take().is_some() {
            state.retry_after = Instant::now() + RETRY_AFTER;
            tracing::warn!(command, kind = ?error.kind(), "Redis command failed; using PostgreSQL");
        }
    }
}

use std::{io, net::SocketAddr, process::ExitCode, sync::Arc};

use tokio::net::TcpListener;

use crate::{config::ServerConfig, database::connect_pool, logging, middleware, modules};

pub async fn run() -> ExitCode {
    let config = match ServerConfig::load() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("Invalid configuration: {error}");
            return ExitCode::FAILURE;
        }
    };
    let cache_metrics = Arc::new(modules::CacheMetrics::default());
    let snapshots = Arc::new(modules::SnapshotStore::new(
        config.cache_ttl,
        config.cache_refresh_interval,
    ));
    let cache_statistics = cache_metrics.clone();
    let _logs = match logging::initialize(&config.log, move || cache_statistics.statistics()) {
        Ok(guards) => guards,
        Err(error) => {
            eprintln!("Logging startup failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    match serve(config, cache_metrics, snapshots).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!(%error, "API stopped with an error");
            ExitCode::FAILURE
        }
    }
}

async fn serve(
    config: ServerConfig,
    cache_metrics: Arc<modules::CacheMetrics>,
    snapshots: Arc<modules::SnapshotStore>,
) -> Result<(), &'static str> {
    let shutdown = Shutdown::register().map_err(|_| "failed to register shutdown signal")?;
    let pool = connect_pool(&config.env.database, &config.pool)
        .await
        .map_err(|error| {
            use crate::database::DatabaseError::*;
            match error {
                InvalidUrl => "invalid DATABASE_URL",
                Timeout => "PostgreSQL connection timed out",
                ConnectionFailed => "PostgreSQL connection failed",
            }
        })?;
    tracing::info!(
        max_connections = config.pool.max_connections,
        min_connections = config.pool.min_connections,
        "PostgreSQL pool connected"
    );

    let app = middleware::apply(
        modules::router(pool.clone(), cache_metrics, snapshots),
        &config.http,
    );
    let listener = TcpListener::bind((config.env.app_host.as_str(), config.env.app_port))
        .await
        .map_err(|_| "failed to bind HTTP listener")?;
    let local = listener
        .local_addr()
        .map_err(|_| "failed to read HTTP listener address")?;
    tracing::info!(address = %local, version = env!("CARGO_PKG_VERSION"), "HTTP server listening");

    let result = axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        shutdown.wait().await;
        tracing::info!("Shutdown signal received; draining HTTP requests");
    })
    .await;
    pool.close().await;
    if result.is_ok() {
        tracing::info!("HTTP server stopped; PostgreSQL pool closed");
    }
    result.map_err(|_| "HTTP server failed")
}

struct Shutdown {
    #[cfg(unix)]
    interrupt: tokio::signal::unix::Signal,
    #[cfg(unix)]
    terminate: tokio::signal::unix::Signal,
    #[cfg(windows)]
    interrupt: tokio::signal::windows::CtrlC,
    #[cfg(windows)]
    terminate: tokio::signal::windows::CtrlBreak,
}

impl Shutdown {
    fn register() -> io::Result<Self> {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            Ok(Self {
                interrupt: signal(SignalKind::interrupt())?,
                terminate: signal(SignalKind::terminate())?,
            })
        }
        #[cfg(windows)]
        {
            Ok(Self {
                interrupt: tokio::signal::windows::ctrl_c()?,
                terminate: tokio::signal::windows::ctrl_break()?,
            })
        }
    }

    async fn wait(mut self) {
        tokio::select! {
            _ = self.interrupt.recv() => {},
            _ = self.terminate.recv() => {},
        }
    }
}

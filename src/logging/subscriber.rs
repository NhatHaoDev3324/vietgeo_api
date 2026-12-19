use std::io::{self, IsTerminal};

use serde::Serialize;
use tracing::{Level, level_filters::LevelFilter};
use tracing_subscriber::{filter::filter_fn, fmt, layer::SubscriberExt};

use crate::config::LogConfig;

use super::health::{HEALTH_NAME, LogHealth};
use super::queue::{LogWorker, QUEUE_RECORDS, queued};
use super::rotating::rotating_file;

const APP_TARGET: &str = env!("CARGO_CRATE_NAME");
const APP_MODULE_PREFIX: &str = concat!(env!("CARGO_CRATE_NAME"), "::");
pub(super) const REQUEST_TARGET: &str = concat!(env!("CARGO_CRATE_NAME"), "::request");
pub(super) const ACCESS_TARGET: &str = concat!(env!("CARGO_CRATE_NAME"), "::access");

#[must_use = "keep the logging guards alive until the server has stopped"]
pub(crate) struct LogGuards {
    _console: Option<LogWorker>,
    _file: Option<LogWorker>,
    _health: LogHealth,
}

pub(crate) fn initialize<T: Serialize + PartialEq + Send + 'static>(
    config: &LogConfig,
    cache_statistics: impl Fn() -> T + Send + 'static,
) -> Result<LogGuards, &'static str> {
    let (subscriber, guards) = build_subscriber(config, cache_statistics)?;
    tracing::subscriber::set_global_default(subscriber)
        .map_err(|_| "could not install the logging subscriber")?;
    Ok(guards)
}

pub(super) fn build_subscriber<T: Serialize + PartialEq + Send + 'static>(
    config: &LogConfig,
    cache_statistics: impl Fn() -> T + Send + 'static,
) -> Result<(impl tracing::Subscriber + Send + Sync, LogGuards), &'static str> {
    let (file, file_guard) = config
        .file
        .then(|| queued(rotating_file(config)?, QUEUE_RECORDS))
        .transpose()?
        .unzip();
    let (console, console_guard) = config
        .console
        .then(|| queued(io::stderr(), QUEUE_RECORDS))
        .transpose()?
        .unzip();
    let health = LogHealth::start(
        config.directory.join(HEALTH_NAME),
        console.as_ref().map(|writer| writer.counters.clone()),
        file.as_ref().map(|writer| writer.counters.clone()),
        cache_statistics,
    )?;
    let enabled = config.console || config.file;
    let level = config.level;
    let application = filter_fn(move |meta| {
        let target = meta.target();
        enabled
            && (target == APP_TARGET
                || target.starts_with(APP_MODULE_PREFIX)
                || target == "sqlx::pool::acquire")
            && (*meta.level() <= level
                || (*meta.level() == Level::INFO
                    && ((meta.is_span() && target == REQUEST_TARGET)
                        || (meta.is_event() && target == ACCESS_TARGET))))
    })
    .with_max_level_hint(if enabled {
        level.max(LevelFilter::INFO)
    } else {
        LevelFilter::OFF
    });
    let subscriber = tracing_subscriber::registry()
        .with(file.map(|writer| {
            fmt::layer()
                .with_ansi(false)
                .log_internal_errors(false)
                .with_writer(writer)
        }))
        .with(console.map(|writer| {
            fmt::layer()
                .with_ansi(io::stderr().is_terminal())
                .log_internal_errors(false)
                .with_writer(writer)
        }))
        .with(application);
    Ok((
        subscriber,
        LogGuards {
            _console: console_guard,
            _file: file_guard,
            _health: health,
        },
    ))
}

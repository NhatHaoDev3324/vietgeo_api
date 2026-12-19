use std::path::PathBuf;

use tracing::level_filters::LevelFilter;

use crate::config::source::Values;

pub(crate) struct LogConfig {
    pub level: LevelFilter,
    pub directory: PathBuf,
    pub max_bytes: usize,
    pub max_files: usize,
    pub console: bool,
    pub file: bool,
}

impl LogConfig {
    pub(super) fn load(values: &Values) -> Result<Self, &'static str> {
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

use std::{fmt, hash::Hash};

use crate::config::source::Values;

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct DatabaseConfig {
    pub(crate) url: String,
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Env {
    pub app_name: String,
    pub app_host: String,
    pub app_port: u16,
    pub database: DatabaseConfig,
}

#[derive(Debug)]
pub struct ConfigurationError(&'static str);

impl fmt::Display for ConfigurationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Invalid configuration: {}", self.0)
    }
}

impl std::error::Error for ConfigurationError {}

impl DatabaseConfig {
    pub fn load() -> Result<Self, ConfigurationError> {
        let values = Values::load().map_err(ConfigurationError)?;
        Self::from_values(&values).map_err(ConfigurationError)
    }

    fn from_values(values: &Values) -> Result<Self, &'static str> {
        Ok(Self {
            url: values
                .get("DATABASE_URL")
                .filter(|url| !url.trim().is_empty())
                .ok_or("DATABASE_URL is required")?,
        })
    }
}

impl Env {
    pub(super) fn from_values(values: &Values) -> Result<Self, &'static str> {
        Ok(Self {
            app_name: values
                .get("APP_NAME")
                .unwrap_or_else(|| "Rust Backend".into()),
            app_host: values.get("APP_HOST").unwrap_or_else(|| "127.0.0.1".into()),
            app_port: values.parse("APP_PORT", 3000)?,
            database: DatabaseConfig::from_values(values)?,
        })
    }
}

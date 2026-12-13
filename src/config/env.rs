use std::{collections::HashMap, env, fmt, io::ErrorKind, path::Path};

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

pub(super) struct Values(HashMap<String, String>);

impl Values {
    pub(super) fn load() -> Result<Self, &'static str> {
        read_dotenv(Path::new(".env")).map(Self)
    }

    pub(super) fn get(&self, key: &str) -> Option<String> {
        env::var(key).ok().or_else(|| self.0.get(key).cloned())
    }

    pub(super) fn parse<T: std::str::FromStr>(
        &self,
        key: &'static str,
        default: T,
    ) -> Result<T, &'static str> {
        self.get(key)
            .map_or(Ok(default), |value| value.parse().map_err(|_| key))
    }

    pub(super) fn limit(
        &self,
        key: &'static str,
        default: u32,
        min: u32,
        max: u32,
    ) -> Result<u32, &'static str> {
        let value = self.parse(key, default)?;
        (min..=max).contains(&value).then_some(value).ok_or(key)
    }
}

fn read_dotenv(path: &Path) -> Result<HashMap<String, String>, &'static str> {
    let entries = match dotenvy::from_path_iter(path) {
        Ok(entries) => entries,
        Err(dotenvy::Error::Io(error)) if error.kind() == ErrorKind::NotFound => {
            return Ok(HashMap::new());
        }
        Err(_) => return Err("Failed to load .env file"),
    };
    let mut values = HashMap::new();
    for entry in entries {
        let (key, value) = entry.map_err(|error| match error {
            dotenvy::Error::LineParse(..) => "Invalid syntax in .env",
            _ => "Failed to load .env file",
        })?;
        values.entry(key).or_insert(value);
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dotenv_is_optional_but_syntax_errors_are_not() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".env");
        assert!(read_dotenv(&path).unwrap().is_empty());

        std::fs::write(&path, "APP_HOST=127.0.0.1\n").unwrap();
        assert_eq!(read_dotenv(&path).unwrap()["APP_HOST"], "127.0.0.1");

        std::fs::write(&path, "APP_HOST='unterminated\n").unwrap();
        assert_eq!(read_dotenv(&path).unwrap_err(), "Invalid syntax in .env");
    }
}

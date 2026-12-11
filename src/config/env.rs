use std::{collections::HashMap, env, sync::LazyLock};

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

pub static ENV: LazyLock<Env> =
    LazyLock::new(|| Env::load().unwrap_or_else(|error| panic!("{error}")));

impl Env {
    pub(crate) fn load() -> Result<Self, &'static str> {
        Self::from_values(&Values::load()?)
    }

    pub(super) fn from_values(values: &Values) -> Result<Self, &'static str> {
        Ok(Self {
            app_name: values
                .get("APP_NAME")
                .unwrap_or_else(|| "Rust Backend".into()),
            app_host: values.get("APP_HOST").unwrap_or_else(|| "127.0.0.1".into()),
            app_port: values.parse("APP_PORT", 3000)?,
            database: DatabaseConfig {
                url: values
                    .get("DATABASE_URL")
                    .filter(|url| !url.trim().is_empty())
                    .ok_or("DATABASE_URL is required")?,
            },
        })
    }
}

pub(super) struct Values(HashMap<String, String>);

impl Values {
    pub(super) fn load() -> Result<Self, &'static str> {
        read_dotenv().map(Self)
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

fn read_dotenv() -> Result<HashMap<String, String>, &'static str> {
    let mut values = HashMap::new();
    for entry in dotenvy::dotenv_iter().map_err(|_| "Failed to load .env file")? {
        let (key, value) = entry.map_err(|error| match error {
            dotenvy::Error::LineParse(..) => "Invalid syntax in .env",
            _ => "Failed to load .env file",
        })?;
        values.entry(key).or_insert(value);
    }
    Ok(values)
}

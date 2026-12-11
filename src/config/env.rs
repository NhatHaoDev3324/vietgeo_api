use std::{collections::HashMap, env, sync::LazyLock};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Env {
    pub app_name: String,
    pub app_host: String,
    pub app_port: u16,
}

pub static ENV: LazyLock<Env> = LazyLock::new(|| {
    let mut file_env = read_dotenv();
    let mut get_env = |key| env::var(key).ok().or_else(|| file_env.remove(key));

    Env {
        app_name: get_env("APP_NAME").unwrap_or_else(|| "Rust Backend".into()),
        app_host: get_env("APP_HOST").unwrap_or_else(|| "127.0.0.1".into()),
        app_port: get_env("APP_PORT")
            .map(|port| port.parse().expect("Invalid ENV: APP_PORT"))
            .unwrap_or(3000),
    }
});

fn read_dotenv() -> HashMap<String, String> {
    let mut values = HashMap::new();
    for entry in dotenvy::dotenv_iter().expect("Failed to load .env file") {
        let (key, value) = entry.unwrap_or_else(|error| match error {
            dotenvy::Error::LineParse(..) => panic!("Invalid syntax in .env"),
            error => panic!("Failed to load .env file: {error}"),
        });
        values.entry(key).or_insert(value);
    }
    values
}

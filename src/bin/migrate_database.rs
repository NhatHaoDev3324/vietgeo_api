use sqlx::{
    Connection,
    migrate::{MigrateError, Migrator},
};
use std::{env, path::PathBuf, process::ExitCode};
use vietgeo_api::{config::DatabaseConfig, database::connect_session};

fn migration_error(error: MigrateError) -> String {
    match error {
        MigrateError::ExecuteMigration(error, version) => match error.as_database_error() {
            Some(error) => format!(
                "migration {version}: PostgreSQL SQLSTATE {}",
                error.code().as_deref().unwrap_or("unknown")
            ),
            None => format!("migration {version}: database execution failed"),
        },
        MigrateError::Execute(_) => "migration tracking or database operation failed".into(),
        error => error.to_string(),
    }
}

async fn migrate(path: PathBuf) -> Result<(), String> {
    let migrator = Migrator::new(path.as_path())
        .await
        .map_err(migration_error)?;
    for pair in migrator.migrations.windows(2) {
        if pair[0].version == pair[1].version {
            return Err(format!("Trùng phiên bản migration {}", pair[0].version));
        }
    }
    if migrator
        .iter()
        .any(|migration| migration.no_tx || migration.migration_type.is_down_migration())
    {
        return Err("only forward transactional migrations are supported".into());
    }
    let config = DatabaseConfig::load().map_err(|error| error.to_string())?;
    let mut conn = connect_session(&config)
        .await
        .map_err(|error| error.to_string())?;
    let result = migrator.run(&mut conn).await.map_err(migration_error);
    let closed = conn.close().await;
    result.and(closed.map_err(|_| "failed to close migration connection".into()))
}

#[tokio::main]
async fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let Some(path) = args
        .next()
        .filter(|path| !path.is_empty() && args.next().is_none())
    else {
        eprintln!("Cách dùng: migrate_database <thư-mục-migration>");
        return ExitCode::from(2);
    };
    match migrate(path.into()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

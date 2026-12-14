mod export;
mod import;
mod validation;

use std::{env, error::Error, path::PathBuf, process::ExitCode};

const V1_FILES: [&str; 3] = ["provinces.json", "districts.json", "wards.json"];
type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;

#[tokio::main]
async fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let action = args.next();
    let dir = args.next().filter(|arg| !arg.is_empty()).map(PathBuf::from);
    let result = match (
        action.as_deref().and_then(|arg| arg.to_str()),
        dir,
        args.next(),
    ) {
        (Some("import-all"), Some(dir), None) => import::run(&dir).await,
        (Some("export"), Some(dir), None) => export::run(&dir).await,
        _ => {
            eprintln!("Usage: catalog_data <import-all|export> <data-dir>");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

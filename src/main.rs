use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    vietgeo_api::server::run().await
}

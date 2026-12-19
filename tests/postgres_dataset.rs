#[path = "postgres_dataset/mod.rs"]
mod suite;

use std::{env, path::Path};

#[tokio::test]
#[ignore = "requires a fresh loopback PostgreSQL database named vietgeo_verify"]
async fn postgres_dataset_end_to_end() {
    suite::run(Path::new(env!("CARGO_MANIFEST_DIR"))).await;
}

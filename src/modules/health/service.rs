use std::time::Duration;

use sqlx::PgPool;

use crate::response::ApiError;

use super::repository;

pub(super) async fn check_readiness(pool: &PgPool) -> Result<(), ApiError> {
    match tokio::time::timeout(Duration::from_secs(1), repository::catalogs_ready(pool)).await {
        Ok(Ok(true)) => Ok(()),
        Ok(Ok(false)) => Err(ApiError::not_ready()),
        Ok(Err(error)) => {
            let _ = ApiError::from(error);
            Err(ApiError::not_ready())
        }
        Err(_) => {
            tracing::warn!(
                target: "vietgeo_api::modules::app_check::service",
                "PostgreSQL readiness probe timed out",
            );
            Err(ApiError::not_ready())
        }
    }
}

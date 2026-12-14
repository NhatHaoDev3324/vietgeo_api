use std::time::Duration;

use sqlx::PgPool;

use crate::response::ApiError;

use super::{model::Status, repository};

pub(super) async fn ready(pool: &PgPool) -> Result<Status, ApiError> {
    match tokio::time::timeout(Duration::from_secs(1), repository::catalogs_ready(pool)).await {
        Ok(Ok(true)) => Ok(Status::Ready),
        Ok(Ok(false)) => Err(ApiError::not_ready()),
        Ok(Err(error)) => {
            let _ = ApiError::from(error);
            Err(ApiError::not_ready())
        }
        Err(_) => {
            tracing::warn!("PostgreSQL readiness probe timed out");
            Err(ApiError::not_ready())
        }
    }
}

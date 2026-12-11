pub(super) mod repository;

use serde::Serialize;
use sqlx::PgPool;

use crate::{
    cache::{Key, Lifetime},
    response::ApiError,
};

use super::query::validate_version;

pub(super) struct Snapshot {
    pub id: i64,
    pub version: String,
    pub hash: String,
}

impl Snapshot {
    pub fn cache_key<T>(
        &self,
        resource: &'static str,
        params: T,
        lifetime: Lifetime,
    ) -> Key<'_, T> {
        Key {
            snapshot_id: self.id,
            snapshot_hash: &self.hash,
            snapshot_version: &self.version,
            resource,
            params,
            lifetime,
        }
    }

    pub fn attach<T>(self, data: T) -> SnapshotData<T> {
        SnapshotData {
            dataset_version: self.version,
            data,
        }
    }
}

#[derive(Serialize)]
pub(super) struct SnapshotData<T> {
    pub dataset_version: String,
    #[serde(flatten)]
    pub data: T,
}

pub(super) async fn resolve(pool: &PgPool, version: Option<&str>) -> Result<Snapshot, ApiError> {
    if let Some(version) = version {
        validate_version(version, "dataset_version")?;
    }
    repository::find(pool, version).await?.ok_or_else(|| {
        if version.is_some() {
            ApiError::not_found()
        } else {
            ApiError::dataset_unavailable()
        }
    })
}

use sqlx::PgPool;

use super::Snapshot;

const ACTIVE: &str = "SELECT v.id, v.version_key, encode(v.content_sha256, 'hex')
    FROM dataset_state AS s
    JOIN dataset_versions AS v ON v.id = s.active_dataset_version_id WHERE s.singleton";

pub(in crate::api) async fn find(
    pool: &PgPool,
    version: Option<&str>,
) -> Result<Option<Snapshot>, sqlx::Error> {
    let row: Option<(i64, String, String)> = if let Some(version) = version {
        sqlx::query_as("SELECT id, version_key, encode(content_sha256, 'hex') FROM dataset_versions WHERE version_key = $1")
            .bind(version).fetch_optional(pool).await?
    } else {
        sqlx::query_as(ACTIVE).fetch_optional(pool).await?
    };
    Ok(row.map(|(id, version, hash)| Snapshot { id, version, hash }))
}

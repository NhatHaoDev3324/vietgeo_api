use sqlx::PgPool;

use super::Snapshot;

const ACTIVE: &str = "SELECT v.id, v.version_key, encode(v.content_sha256, 'hex')
    FROM dataset_state AS s
    JOIN dataset_versions AS v ON v.id = s.active_dataset_version_id WHERE s.singleton";

pub(super) async fn find_active(pool: &PgPool) -> Result<Option<Snapshot>, sqlx::Error> {
    let row: Option<(i64, String, String)> = sqlx::query_as(ACTIVE).fetch_optional(pool).await?;
    Ok(row.map(|(id, version, hash)| Snapshot { id, version, hash }))
}

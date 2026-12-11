use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use sqlx::{PgPool, Postgres, QueryBuilder, Row, postgres::PgRow};

use crate::{
    api::query::PageRequest,
    dataset::{
        UnitDiff,
        diff::{self, ClaimCounts},
        models::Counts,
    },
};

use super::dto::Metadata;

const METADATA: &str = "SELECT v.version_key AS version, (s.active_dataset_version_id IS NOT DISTINCT FROM v.id) AS active,
    v.format_version, v.source_repository_url, v.source_url, v.license, v.attribution,
    v.built_on, v.law_coverage_through, v.effective_on, v.effective_source_url,
    encode(v.content_sha256, 'hex') AS sha256, v.imported_at
    FROM dataset_versions v LEFT JOIN dataset_state s ON s.singleton";

fn read(row: PgRow) -> Result<Metadata, sqlx::Error> {
    Ok(Metadata {
        version: row.try_get("version")?,
        active: row.try_get("active")?,
        format_version: row.try_get("format_version")?,
        source_repository_url: row.try_get("source_repository_url")?,
        source_url: row.try_get("source_url")?,
        license: row.try_get("license")?,
        attribution: row.try_get("attribution")?,
        built_on: row.try_get::<NaiveDate, _>("built_on")?.to_string(),
        law_coverage_through: row
            .try_get::<NaiveDate, _>("law_coverage_through")?
            .to_string(),
        effective_on: row
            .try_get::<Option<NaiveDate>, _>("effective_on")?
            .map(|date| date.to_string()),
        effective_source_url: row.try_get("effective_source_url")?,
        sha256: row.try_get("sha256")?,
        imported_at: row
            .try_get::<DateTime<Utc>, _>("imported_at")?
            .to_rfc3339_opts(SecondsFormat::AutoSi, true),
    })
}

pub(super) async fn list(pool: &PgPool, page: PageRequest) -> Result<Vec<Metadata>, sqlx::Error> {
    let mut query = QueryBuilder::<Postgres>::new(METADATA);
    query
        .push(" ORDER BY v.imported_at DESC, v.version_key LIMIT ")
        .push_bind(page.limit_plus_one())
        .push(" OFFSET ")
        .push_bind(page.offset());
    query.build().try_map(read).fetch_all(pool).await
}

pub(super) async fn metadata(
    pool: &PgPool,
    version: &str,
) -> Result<Option<Metadata>, sqlx::Error> {
    let mut query = QueryBuilder::<Postgres>::new(METADATA);
    query.push(" WHERE v.version_key = ").push_bind(version);
    query.build().try_map(read).fetch_optional(pool).await
}

pub(super) async fn compare(
    pool: &PgPool,
    from: &str,
    to: &str,
) -> Result<Option<(Counts, Vec<UnitDiff>, ClaimCounts)>, sqlx::Error> {
    let mut conn = pool.acquire().await?;
    let ids: Option<(i64, i64)> = sqlx::query_as(
        "SELECT src.id, dst.id FROM dataset_versions src CROSS JOIN dataset_versions dst
         WHERE src.version_key = $1 AND dst.version_key = $2",
    )
    .bind(from)
    .bind(to)
    .fetch_optional(&mut *conn)
    .await?;
    match ids {
        Some((from, to)) => diff::between_versions(&mut conn, from, to).await.map(Some),
        None => Ok(None),
    }
}

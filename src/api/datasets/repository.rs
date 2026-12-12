use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use sqlx::{PgPool, Postgres, QueryBuilder, Row, postgres::PgRow, types::Json};

use crate::{
    api::query::PageRequest,
    dataset::{diff::ClaimCounts, models::Counts},
};

use super::dto::{COMPLETE_DIFF_LIMIT, Change, Comparison, Metadata};

const METADATA: &str = "SELECT v.version_key AS version, (s.active_dataset_version_id IS NOT DISTINCT FROM v.id) AS active,
    v.format_version, v.built_on, v.law_coverage_through, v.effective_on, v.effective_source_url,
    encode(v.content_sha256, 'hex') AS sha256, v.imported_at
    FROM dataset_versions v LEFT JOIN dataset_state s ON s.singleton";

fn read(row: PgRow) -> Result<Metadata, sqlx::Error> {
    Ok(Metadata {
        version: row.try_get("version")?,
        active: row.try_get("active")?,
        format_version: row.try_get("format_version")?,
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

pub(super) struct VersionIdentity {
    pub id: i64,
    pub hash: String,
}

pub(super) async fn versions(
    pool: &PgPool,
    from: &str,
    to: &str,
) -> Result<Option<(VersionIdentity, VersionIdentity)>, sqlx::Error> {
    let pair: Option<(i64, String, i64, String)> = sqlx::query_as(
        "SELECT src.id, encode(src.content_sha256, 'hex'),
                dst.id, encode(dst.content_sha256, 'hex')
         FROM dataset_versions src CROSS JOIN dataset_versions dst
         WHERE src.version_key = $1 AND dst.version_key = $2",
    )
    .bind(from)
    .bind(to)
    .fetch_optional(pool)
    .await?;
    Ok(pair.map(|(src_id, src_hash, dst_id, dst_hash)| {
        (
            VersionIdentity {
                id: src_id,
                hash: src_hash,
            },
            VersionIdentity {
                id: dst_id,
                hash: dst_hash,
            },
        )
    }))
}

// Match the import comparison: (level, code) is the identity and only profile/payload
// fields participate in equality. NUMERIC equality ignores differences in decimal scale.
macro_rules! unit_diffs_sql {
    ($suffix:literal) => {
        concat!(
            "WITH payloads AS NOT MATERIALIZED (
                SELECT u.dataset_version_id, u.level, u.code, u.name, u.full_name,
                       u.type_key, p.reported_ward_count, parent.code AS parent_code,
                       w.postal_code, w.area_km2, w.reported_population, d.citation,
                       CASE WHEN u.level = 1 THEN p.unit_id IS NULL ELSE w.unit_id IS NULL END AS invalid
                FROM administrative_units u
                LEFT JOIN province_profiles p ON p.unit_id = u.id
                LEFT JOIN ward_profiles w ON w.unit_id = u.id
                LEFT JOIN administrative_units parent ON parent.id = u.parent_id
                LEFT JOIN legal_documents d ON d.id = w.legal_document_id
                WHERE u.catalog = 'current'
            ), unit_diffs AS (
                SELECT COALESCE(src.level, dst.level) AS level, COALESCE(src.code, dst.code) AS code,
                       CASE
                           WHEN src.invalid OR dst.invalid THEN 'invalid'
                           WHEN src.code IS NULL THEN 'added'
                           WHEN dst.code IS NULL THEN 'absent'
                           WHEN ROW(src.name, src.full_name, src.type_key,
                                    src.reported_ward_count, src.parent_code, src.postal_code,
                                    src.area_km2, src.reported_population, src.citation)
                                IS DISTINCT FROM
                                ROW(dst.name, dst.full_name, dst.type_key,
                                    dst.reported_ward_count, dst.parent_code, dst.postal_code,
                                    dst.area_km2, dst.reported_population, dst.citation)
                                THEN 'changed'
                           ELSE 'unchanged'
                       END AS kind
                FROM (SELECT * FROM payloads WHERE dataset_version_id = $1) src
                FULL JOIN (SELECT * FROM payloads WHERE dataset_version_id = $2) dst USING (level, code)
            ) ",
            $suffix
        )
    };
}

// Mapping identity uses origin/target codes rather than DB row IDs and includes
// labels, scope, and both origin and claim dates. GROUP BY groups nullable fields
// together, as in the import comparison's Rust identities.
const COMPARE: &str = unit_diffs_sql!(
    ", unit_counts AS (
        SELECT count(*) FILTER (WHERE kind = 'added')::integer AS added,
               count(*) FILTER (WHERE kind = 'changed')::integer AS changed,
               count(*) FILTER (WHERE kind = 'absent')::integer AS absent,
               count(*) FILTER (WHERE kind = 'unchanged')::integer AS unchanged,
               COALESCE(bool_or(kind = 'invalid'), false) AS invalid
        FROM unit_diffs
    ), claims AS (
        SELECT bool_or(m.dataset_version_id = $1) AS in_src,
               bool_or(m.dataset_version_id = $2) AS in_dst
        FROM administrative_mappings m
        LEFT JOIN administrative_units origin ON origin.id = m.from_unit_id
        JOIN administrative_units target ON target.id = m.to_unit_id
        WHERE m.dataset_version_id IN ($1, $2)
        GROUP BY m.level, origin.code, origin.source_until_on,
                 COALESCE(origin.name, m.unresolved_name),
                 COALESCE(origin.old_district_name, m.unresolved_district_name),
                 COALESCE(origin.old_province_name, m.unresolved_province_name),
                 COALESCE(origin.old_catalog_name, m.unresolved_catalog_name),
                 target.code, m.scope_text, m.source_until_on
    )
    SELECT u.*, CASE WHEN u.added + u.changed + u.absent <= $3 THEN
               (SELECT COALESCE(jsonb_agg(d ORDER BY d.level, d.code COLLATE \"C\"), '[]'::jsonb)
                FROM unit_diffs d WHERE d.kind IN ('added', 'changed', 'absent'))
           END AS items,
           (SELECT jsonb_build_object('added', count(*) FILTER (WHERE NOT in_src),
                                      'absent', count(*) FILTER (WHERE NOT in_dst))
            FROM claims) AS mapping_counts
    FROM unit_counts u"
);

const CHANGES_PAGE: &str = unit_diffs_sql!(
    "SELECT COALESCE(jsonb_agg(d ORDER BY d.level, d.code COLLATE \"C\"), '[]'::jsonb)
     FROM (
         SELECT level, code, kind FROM unit_diffs
         WHERE kind IN ('added', 'changed', 'absent')
         ORDER BY level, code COLLATE \"C\"
         LIMIT $3 OFFSET $4
     ) d"
);

pub(super) async fn compare(pool: &PgPool, from: i64, to: i64) -> Result<Comparison, sqlx::Error> {
    if from == to {
        let unchanged = sqlx::query_scalar(
            "SELECT count(*)::integer FROM administrative_units
             WHERE dataset_version_id = $1 AND catalog = 'current'",
        )
        .bind(from)
        .fetch_one(pool)
        .await?;
        return Ok(Comparison {
            counts: Counts {
                unchanged,
                ..Counts::default()
            },
            mapping_counts: ClaimCounts {
                added: 0,
                absent: 0,
            },
            items: Some(Vec::new()),
        });
    }
    let row = sqlx::query(COMPARE)
        .bind(from)
        .bind(to)
        .bind(COMPLETE_DIFF_LIMIT)
        .fetch_one(pool)
        .await?;
    if row.try_get::<bool, _>("invalid")? {
        return Err(sqlx::Error::Decode(
            "snapshot unit is missing its profile".into(),
        ));
    }
    Ok(Comparison {
        counts: Counts {
            added: row.try_get("added")?,
            changed: row.try_get("changed")?,
            absent: row.try_get("absent")?,
            unchanged: row.try_get("unchanged")?,
        },
        mapping_counts: row.try_get::<Json<_>, _>("mapping_counts")?.0,
        items: row
            .try_get::<Option<Json<_>>, _>("items")?
            .map(|items| items.0),
    })
}

pub(super) async fn changes_page(
    pool: &PgPool,
    from: i64,
    to: i64,
    page: PageRequest,
) -> Result<Vec<Change>, sqlx::Error> {
    let Json(items) = sqlx::query_scalar(CHANGES_PAGE)
        .bind(from)
        .bind(to)
        .bind(page.limit_plus_one())
        .bind(page.offset())
        .fetch_one(pool)
        .await?;
    Ok(items)
}

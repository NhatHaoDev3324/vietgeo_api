use crate::dataset::models::{CurrentUnit, LegacyKey, LegacyLabels, MappingKey, Profile};
use chrono::NaiveDate;

pub(crate) mod audit;
pub(crate) mod publish;
use sqlx::{PgConnection, Row, postgres::PgRow};

pub(crate) struct Version {
    pub id: i64,
    pub key: String,
    pub sha256: Vec<u8>,
    pub built_on: NaiveDate,
    pub law_coverage_through: NaiveDate,
    pub effective_on: Option<NaiveDate>,
    pub effective_source_url: Option<String>,
}

fn version(row: PgRow) -> Result<Version, sqlx::Error> {
    Ok(Version {
        id: row.try_get("id")?,
        key: row.try_get("key")?,
        sha256: row.try_get("sha256")?,
        built_on: row.try_get("built_on")?,
        law_coverage_through: row.try_get("law_coverage_through")?,
        effective_on: row.try_get("effective_on")?,
        effective_source_url: row.try_get("effective_source_url")?,
    })
}

pub(crate) async fn active(conn: &mut PgConnection) -> Result<Option<Version>, sqlx::Error> {
    sqlx::query(
        "SELECT v.id, v.version_key AS key, v.content_sha256 AS sha256, v.built_on,
                v.law_coverage_through, v.effective_on, v.effective_source_url
         FROM dataset_state AS s
         JOIN dataset_versions AS v ON v.id = s.active_dataset_version_id
         WHERE s.singleton",
    )
    .try_map(version)
    .fetch_optional(conn)
    .await
}

pub(crate) async fn existing(
    conn: &mut PgConnection,
    key: &str,
    sha256: &[u8; 32],
) -> Result<Vec<Version>, sqlx::Error> {
    sqlx::query(
        "SELECT id, version_key AS key, content_sha256 AS sha256, built_on,
                law_coverage_through, effective_on, effective_source_url
         FROM dataset_versions
         WHERE version_key = $1 OR content_sha256 = $2",
    )
    .bind(key)
    .bind(sha256.as_slice())
    .try_map(version)
    .fetch_all(conn)
    .await
}

pub(crate) async fn types(
    conn: &mut PgConnection,
) -> Result<Vec<(i16, String, String)>, sqlx::Error> {
    sqlx::query_as("SELECT level, source_label, key FROM administrative_types")
        .fetch_all(conn)
        .await
}

pub(crate) async fn snapshot(
    conn: &mut PgConnection,
    id: i64,
) -> Result<(Vec<CurrentUnit>, Vec<MappingKey>), sqlx::Error> {
    let units = sqlx::query(
        "SELECT u.level, u.code, u.name, u.full_name, u.type_key, u.source_url AS url,
                p.reported_ward_count AS ward_count, parent.code AS parent_code,
                w.postal_code, w.area_km2 AS area, w.reported_population AS population,
                d.citation
         FROM administrative_units AS u
         LEFT JOIN province_profiles AS p ON p.unit_id = u.id
         LEFT JOIN ward_profiles AS w ON w.unit_id = u.id
         LEFT JOIN administrative_units AS parent ON parent.id = u.parent_id
         LEFT JOIN legal_documents AS d ON d.id = w.legal_document_id
         WHERE u.dataset_version_id = $1 AND u.catalog = 'current'",
    )
    .bind(id)
    .try_map(|row: PgRow| {
        // A missing profile must fail decoding rather than omit the unit from the diff.
        let profile = if row.try_get::<i16, _>("level")? == 1 {
            Profile::Province {
                ward_count: row.try_get("ward_count")?,
            }
        } else {
            Profile::Ward {
                parent_code: row.try_get("parent_code")?,
                postal_code: row.try_get("postal_code")?,
                area: row.try_get("area")?,
                population: row.try_get("population")?,
                citation: row.try_get("citation")?,
            }
        };
        Ok(CurrentUnit {
            code: row.try_get("code")?,
            name: row.try_get("name")?,
            full_name: row.try_get("full_name")?,
            type_key: row.try_get("type_key")?,
            url: row.try_get("url")?,
            profile,
            row: 0,
        })
    })
    .fetch_all(&mut *conn)
    .await?;

    let mappings = sqlx::query(
        "SELECT m.level, origin.code AS from_code, origin.source_until_on AS from_until,
                COALESCE(origin.name, m.unresolved_name) AS old_name,
                COALESCE(origin.old_district_name, m.unresolved_district_name) AS old_district,
                COALESCE(origin.old_province_name, m.unresolved_province_name) AS old_province,
                COALESCE(origin.old_catalog_name, m.unresolved_catalog_name) AS old_alias,
                target.code AS to_code, m.scope_text AS scope, m.source_until_on AS claim_until
         FROM administrative_mappings AS m
         LEFT JOIN administrative_units AS origin ON origin.id = m.from_unit_id
         JOIN administrative_units AS target ON target.id = m.to_unit_id
         WHERE m.dataset_version_id = $1",
    )
    .bind(id)
    .try_map(|row: PgRow| {
        let from = match row.try_get("from_code")? {
            Some(code) => Some(LegacyKey {
                code,
                until: row.try_get("from_until")?,
            }),
            None => None,
        };
        Ok(MappingKey {
            level: row.try_get("level")?,
            from,
            labels: LegacyLabels {
                name: row.try_get("old_name")?,
                district: row.try_get("old_district")?,
                province: row.try_get("old_province")?,
                alias: row.try_get("old_alias")?,
            },
            to_code: row.try_get("to_code")?,
            scope: row.try_get("scope")?,
            until: row.try_get("claim_until")?,
        })
    })
    .fetch_all(conn)
    .await?;

    Ok((units, mappings))
}

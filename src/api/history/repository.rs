use sqlx::{PgPool, Postgres, QueryBuilder, Row, postgres::PgRow};

use crate::api::{
    query::{PageRequest, Search},
    search_sql::push_name_match,
};

use super::dto::{LegacyLabels, LegacyUnit, Mapping, Origin, Target};

fn legacy_labels(row: &PgRow) -> Result<LegacyLabels, sqlx::Error> {
    Ok(LegacyLabels {
        name: row.try_get("name")?,
        province_name: row.try_get("province_name")?,
        district_name: row.try_get("district_name")?,
        catalog_name: row.try_get("catalog_name")?,
        source_until_on: row.try_get("legacy_until")?,
    })
}

pub(super) async fn legacy(
    pool: &PgPool,
    version: i64,
    code: Option<(i16, &str)>,
    search: Option<&Search<'_>>,
    page: PageRequest,
) -> Result<Vec<LegacyUnit>, sqlx::Error> {
    let mut query = QueryBuilder::<Postgres>::new(
        "SELECT u.level, u.code, u.name, u.old_province_name AS province_name, u.old_district_name AS district_name,
                u.old_catalog_name AS catalog_name, to_char(u.source_until_on, 'YYYY-MM-DD') AS legacy_until
         FROM administrative_units u WHERE u.catalog = 'legacy' AND u.dataset_version_id = ",
    );
    query.push_bind(version);
    if let Some((level, code)) = code {
        query
            .push(" AND u.level = ")
            .push_bind(level)
            .push(" AND u.code = ")
            .push_bind(code);
    }
    match search {
        Some(Search::Code(code)) => {
            query
                .push(" AND u.level = ")
                .push_bind(if code.len() == 2 { 1i16 } else { 2i16 })
                .push(" AND u.code = ")
                .push_bind(*code);
        }
        Some(Search::Name(name)) => {
            query.push(" AND (");
            push_name_match(&mut query, "u.name", name);
            query.push(" OR ");
            push_name_match(&mut query, "u.old_catalog_name", name);
            query.push(")");
        }
        None => {}
    }
    query
        .push(" ORDER BY u.level, u.code, u.source_until_on NULLS FIRST LIMIT ")
        .push_bind(page.limit_plus_one())
        .push(" OFFSET ")
        .push_bind(page.offset());
    query
        .build()
        .try_map(|row| {
            Ok(LegacyUnit {
                level: row.try_get("level")?,
                code: row.try_get("code")?,
                labels: legacy_labels(&row)?,
            })
        })
        .fetch_all(pool)
        .await
}

pub(super) async fn mappings(
    pool: &PgPool,
    version: i64,
    from: Option<(i16, &str)>,
    to: Option<(i16, &str)>,
    page: PageRequest,
) -> Result<Vec<Mapping>, sqlx::Error> {
    // Filter and page before decorating either endpoint. After a publish,
    // table statistics may still describe only the previous snapshot.
    let mut query = QueryBuilder::<Postgres>::new(
        "WITH page AS MATERIALIZED (
            SELECT m.level, m.from_unit_id, m.to_unit_id, m.source_row_number, m.scope_text,
                   m.source_until_on, m.unresolved_name, m.unresolved_province_name,
                   m.unresolved_district_name, m.unresolved_catalog_name
            FROM administrative_mappings m WHERE m.dataset_version_id = ",
    );
    query.push_bind(version);
    if let Some((level, code)) = from {
        query.push(" AND m.from_unit_id = ANY(ARRAY(SELECT id FROM administrative_units WHERE catalog = 'legacy' AND dataset_version_id = ")
            .push_bind(version).push(" AND level = ").push_bind(level).push(" AND code = ").push_bind(code).push("))");
    }
    if let Some((level, code)) = to {
        query.push(" AND m.to_unit_id = (SELECT id FROM administrative_units WHERE catalog = 'current' AND dataset_version_id = ")
            .push_bind(version).push(" AND level = ").push_bind(level).push(" AND code = ").push_bind(code).push(")");
    }
    query
        .push(" ORDER BY m.source_row_number LIMIT ")
        .push_bind(page.limit_plus_one())
        .push(" OFFSET ")
        .push_bind(page.offset())
        .push(
            ") SELECT m.level, origin.code AS from_code, COALESCE(origin.name, m.unresolved_name) AS name,
                      COALESCE(origin.old_province_name, m.unresolved_province_name) AS province_name,
                      COALESCE(origin.old_district_name, m.unresolved_district_name) AS district_name,
                      COALESCE(origin.old_catalog_name, m.unresolved_catalog_name) AS catalog_name,
                      to_char(origin.source_until_on, 'YYYY-MM-DD') AS legacy_until,
                      target.code AS to_code, target.name AS target_name, m.scope_text,
                      to_char(m.source_until_on, 'YYYY-MM-DD') AS claim_until
               FROM page m
               LEFT JOIN administrative_units origin ON origin.id = m.from_unit_id
               JOIN administrative_units target ON target.id = m.to_unit_id
               ORDER BY m.source_row_number",
        );
    query
        .build()
        .try_map(|row| {
            Ok(Mapping {
                level: row.try_get("level")?,
                from: Origin {
                    code: row.try_get("from_code")?,
                    labels: legacy_labels(&row)?,
                },
                to: Target {
                    code: row.try_get("to_code")?,
                    name: row.try_get("target_name")?,
                },
                scope_text: row.try_get("scope_text")?,
                source_until_on: row.try_get("claim_until")?,
            })
        })
        .fetch_all(pool)
        .await
}

use sqlx::{PgPool, Postgres, QueryBuilder, Row, postgres::PgRow};

use crate::api::{
    query::Search,
    search_sql::{push_folded_name, push_name_match},
};

use super::{
    dto::{Detail, Profile, Unit},
    model::{Filter, Sort},
};

fn unit(row: &PgRow) -> Result<Unit, sqlx::Error> {
    Ok(Unit {
        level: row.try_get("level")?,
        code: row.try_get("code")?,
        name: row.try_get("name")?,
        full_name: row.try_get("full_name")?,
        type_key: row.try_get("type_key")?,
        parent_code: row.try_get("parent_code")?,
    })
}

pub(super) async fn historical_tree_rows(pool: &PgPool) -> Result<Vec<Unit>, sqlx::Error> {
    sqlx::query(
        "SELECT u.level, u.code, u.name, u.full_name, u.type_key, u.parent_code
         FROM public.pre_merge_units u
         LEFT JOIN public.pre_merge_units d ON u.level = 3 AND d.level = 2 AND d.code = u.parent_code
         ORDER BY CASE u.level WHEN 1 THEN u.code WHEN 2 THEN u.parent_code ELSE d.parent_code END,
                  CASE u.level WHEN 2 THEN u.code WHEN 3 THEN u.parent_code END NULLS FIRST,
                  u.level, u.code",
    )
    .try_map(|row| unit(&row))
    .fetch_all(pool)
    .await
}

pub(super) async fn current_tree_rows(
    pool: &PgPool,
    version: i64,
) -> Result<Vec<Unit>, sqlx::Error> {
    sqlx::query(
        "SELECT u.level, u.code, u.name, u.full_name, u.type_key, parent.code AS parent_code
         FROM administrative_units u LEFT JOIN administrative_units parent ON parent.id = u.parent_id
         WHERE u.dataset_version_id = $1
         ORDER BY COALESCE(parent.code, u.code), u.level, u.code",
    )
    .bind(version)
    .try_map(|row| unit(&row))
    .fetch_all(pool)
    .await
}

pub(super) async fn historical_list(
    pool: &PgPool,
    filter: &Filter<'_>,
) -> Result<Vec<Unit>, sqlx::Error> {
    let mut query = QueryBuilder::new(
        "SELECT u.level, u.code, u.name, u.full_name, u.type_key, u.parent_code
         FROM public.pre_merge_units u WHERE u.level = ",
    );
    query.push_bind(filter.level);
    if let Some(code) = filter.parent_code {
        if code.len() == 2 {
            query
                .push(" AND u.parent_code IN (SELECT code FROM public.pre_merge_units WHERE level = 2 AND parent_code = ")
                .push_bind(code)
                .push(")");
        } else {
            query.push(" AND u.parent_code = ").push_bind(code);
        }
    }
    fetch_list(pool, query, filter).await
}

pub(super) async fn current_list(
    pool: &PgPool,
    version: i64,
    filter: &Filter<'_>,
) -> Result<Vec<Unit>, sqlx::Error> {
    let mut query = QueryBuilder::new(
        "SELECT u.level, u.code, u.name, u.full_name, u.type_key, parent.code AS parent_code
         FROM administrative_units u LEFT JOIN administrative_units parent ON parent.id = u.parent_id
         WHERE u.dataset_version_id = ",
    );
    query
        .push_bind(version)
        .push(" AND u.level = ")
        .push_bind(filter.level);
    if let Some(code) = filter.parent_code {
        query
            .push(" AND u.parent_id = (SELECT id FROM administrative_units WHERE level = 1 AND dataset_version_id = ")
            .push_bind(version)
            .push(" AND code = ")
            .push_bind(code)
            .push(")");
    }
    fetch_list(pool, query, filter).await
}

async fn fetch_list<'args>(
    pool: &PgPool,
    mut query: QueryBuilder<'args, Postgres>,
    filter: &'args Filter<'_>,
) -> Result<Vec<Unit>, sqlx::Error> {
    if let Some(key) = filter.type_key {
        query.push(" AND u.type_key = ").push_bind(key);
    }
    match &filter.search {
        Some(Search::Code(code)) => {
            query.push(" AND u.code = ").push_bind(*code);
        }
        Some(Search::Name(name)) => {
            query.push(" AND (");
            push_name_match(&mut query, "u.name", name);
            query.push(" OR ");
            push_name_match(&mut query, "u.full_name", name);
            query.push(")");
        }
        None => {}
    }
    query.push(" ORDER BY ");
    if matches!(filter.sort, Sort::Name) {
        push_folded_name(&mut query, "u.name");
        query.push(", ");
    }
    query.push("u.code");
    query
        .build()
        .try_map(|row| unit(&row))
        .fetch_all(pool)
        .await
}

pub(super) async fn historical_detail(
    pool: &PgPool,
    level: i16,
    code: &str,
) -> Result<Option<Unit>, sqlx::Error> {
    sqlx::query(
        "SELECT level, code, name, full_name, type_key, parent_code
         FROM public.pre_merge_units WHERE level = $1 AND code = $2",
    )
    .bind(level)
    .bind(code)
    .try_map(|row| unit(&row))
    .fetch_optional(pool)
    .await
}

pub(super) async fn current_detail(
    pool: &PgPool,
    version: i64,
    level: i16,
    code: &str,
) -> Result<Option<Detail>, sqlx::Error> {
    sqlx::query(
        "SELECT u.level, u.code, u.name, u.full_name, u.type_key, parent.code AS parent_code,
                p.reported_ward_count, w.postal_code, w.area_km2::text AS area_km2, w.reported_population,
                d.citation AS source_citation
         FROM administrative_units u
         LEFT JOIN administrative_units parent ON parent.id = u.parent_id
         LEFT JOIN province_profiles p ON p.unit_id = u.id
         LEFT JOIN ward_profiles w ON w.unit_id = u.id
         LEFT JOIN legal_documents d ON d.id = w.legal_document_id
         WHERE u.dataset_version_id = $1 AND u.level = $2 AND u.code = $3",
    )
    .bind(version)
    .bind(level)
    .bind(code)
    .try_map(|row| {
        let unit = unit(&row)?;
        let profile = if unit.level == 1 {
            Profile::Province {
                reported_ward_count: row.try_get("reported_ward_count")?,
            }
        } else {
            Profile::Ward {
                postal_code: row.try_get("postal_code")?,
                area_km2: row.try_get("area_km2")?,
                reported_population: row.try_get("reported_population")?,
                source_citation: row.try_get("source_citation")?,
            }
        };
        Ok(Detail { unit, profile })
    })
    .fetch_optional(pool)
    .await
}

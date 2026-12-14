use sqlx::{PgPool, Postgres, QueryBuilder, Row, postgres::PgRow};

use crate::api::{
    query::Search,
    search_sql::{push_folded_name, push_name_match},
};

use super::model::{Filter, Sort, UnitRow};

const CURRENT_SELECT: &str = "SELECT u.code, u.name, u.full_name, u.type_key, u.slug
    FROM (VALUES (1)) anchor(n) LEFT JOIN administrative_units_v2 u ON u.level = ";
const CURRENT_PRESENCE: &str =
    " WHERE u.code IS NOT NULL OR NOT EXISTS (SELECT FROM administrative_units_v2)";

pub(super) async fn generation(
    pool: &PgPool,
    historical: bool,
) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar(if historical {
        "SELECT max(id) FROM public.administrative_units_v1"
    } else {
        "SELECT max(id) FROM public.administrative_units_v2"
    })
    .fetch_one(pool)
    .await
}

fn unit(row: PgRow) -> Result<UnitRow, sqlx::Error> {
    Ok(UnitRow {
        code: row.try_get("code")?,
        name: row.try_get("name")?,
        full_name: row.try_get("full_name")?,
        type_key: row.try_get("type_key")?,
        slug: row.try_get("slug")?,
    })
}

fn tree_unit(row: PgRow) -> Result<(i16, UnitRow), sqlx::Error> {
    Ok((row.try_get("level")?, unit(row)?))
}

fn current_unit(row: PgRow) -> Result<Option<UnitRow>, sqlx::Error> {
    let Some(code) = row.try_get("code")? else {
        return Ok(None);
    };
    Ok(Some(UnitRow {
        code,
        name: row.try_get("name")?,
        full_name: row.try_get("full_name")?,
        type_key: row.try_get("type_key")?,
        slug: row.try_get("slug")?,
    }))
}

pub(super) async fn historical_tree_rows(
    pool: &PgPool,
) -> Result<Vec<(i16, UnitRow)>, sqlx::Error> {
    sqlx::query(
        "SELECT u.level, u.code, u.name, u.full_name, u.type_key, u.slug
         FROM public.administrative_units_v1 u
         LEFT JOIN public.administrative_units_v1 parent ON parent.id = u.parent_id
         LEFT JOIN public.administrative_units_v1 grandparent ON grandparent.id = parent.parent_id
         ORDER BY COALESCE(grandparent.code, parent.code, u.code),
                  CASE u.level WHEN 2 THEN u.code WHEN 3 THEN parent.code END NULLS FIRST,
                  u.level, u.code",
    )
    .try_map(tree_unit)
    .fetch_all(pool)
    .await
}

pub(super) async fn current_tree_rows(pool: &PgPool) -> Result<Vec<(i16, UnitRow)>, sqlx::Error> {
    sqlx::query(
        "SELECT u.level, u.code, u.name, u.full_name, u.type_key, u.slug
         FROM administrative_units_v2 u LEFT JOIN administrative_units_v2 parent ON parent.id = u.parent_id
         ORDER BY COALESCE(parent.code, u.code), u.level, u.code",
    )
    .try_map(tree_unit)
    .fetch_all(pool)
    .await
}

pub(super) async fn historical_list(
    pool: &PgPool,
    filter: &Filter<'_>,
) -> Result<Vec<UnitRow>, sqlx::Error> {
    let mut query = QueryBuilder::new(
        "SELECT u.code, u.name, u.full_name, u.type_key, u.slug
         FROM public.administrative_units_v1 u WHERE u.level = ",
    );
    query.push_bind(filter.level);
    if let Some(code) = filter.parent_code {
        if code.len() == 2 {
            query
                .push(" AND u.parent_id IN (SELECT d.id FROM public.administrative_units_v1 d
                    WHERE d.parent_id = (SELECT id FROM public.administrative_units_v1 WHERE level = 1 AND code = ")
                .push_bind(code)
                .push("))");
        } else {
            query
                .push(" AND u.parent_id = (SELECT id FROM public.administrative_units_v1 WHERE level = 2 AND code = ")
                .push_bind(code)
                .push(")");
        }
    }
    push_filters(&mut query, filter, true);
    push_sort(&mut query, filter.sort);
    query.build().try_map(unit).fetch_all(pool).await
}

pub(super) async fn current_list(
    pool: &PgPool,
    filter: &Filter<'_>,
) -> Result<Vec<Option<UnitRow>>, sqlx::Error> {
    let mut query = QueryBuilder::new(CURRENT_SELECT);
    query.push_bind(filter.level);
    if let Some(code) = filter.parent_code {
        query
            .push(" AND u.parent_id = (SELECT id FROM administrative_units_v2 WHERE level = 1 AND code = ")
            .push_bind(code)
            .push(")");
    }
    push_filters(&mut query, filter, filter.level == 1);
    query.push(CURRENT_PRESENCE);
    push_sort(&mut query, filter.sort);
    query.build().try_map(current_unit).fetch_all(pool).await
}

fn push_filters<'args>(
    query: &mut QueryBuilder<'args, Postgres>,
    filter: &'args Filter<'_>,
    match_short_name: bool,
) {
    if let Some(key) = filter.type_key {
        query.push(" AND u.type_key = ").push_bind(key);
    }
    match &filter.search {
        Some(Search::Code(code)) => {
            query.push(" AND u.code = ").push_bind(*code);
        }
        Some(Search::Name(name)) => {
            query.push(" AND (");
            if match_short_name {
                push_name_match(query, "u.name", name);
                query.push(" OR ");
            }
            push_name_match(query, "u.full_name", name);
            query.push(")");
        }
        None => {}
    }
}

fn push_sort(query: &mut QueryBuilder<'_, Postgres>, sort: Sort) {
    query.push(" ORDER BY ");
    if matches!(sort, Sort::Name) {
        push_folded_name(query, "u.name");
        query.push(", ");
    }
    query.push("u.code");
}

pub(super) async fn historical_detail(
    pool: &PgPool,
    level: i16,
    code: &str,
) -> Result<Option<UnitRow>, sqlx::Error> {
    sqlx::query(
        "SELECT code, name, full_name, type_key, slug
         FROM public.administrative_units_v1 WHERE level = $1 AND code = $2",
    )
    .bind(level)
    .bind(code)
    .try_map(unit)
    .fetch_optional(pool)
    .await
}

pub(super) async fn current_detail(
    pool: &PgPool,
    level: i16,
    code: &str,
) -> Result<Option<Option<UnitRow>>, sqlx::Error> {
    let mut query = QueryBuilder::new(CURRENT_SELECT);
    query
        .push_bind(level)
        .push(" AND u.code = ")
        .push_bind(code)
        .push(CURRENT_PRESENCE);
    query
        .build()
        .try_map(current_unit)
        .fetch_optional(pool)
        .await
}

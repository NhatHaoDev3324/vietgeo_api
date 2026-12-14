use sqlx::{PgPool, QueryBuilder, Row, postgres::PgRow};

use crate::modules::catalog::{
    model::{Filter, UnitRow},
    repository::{push_filters, push_sort, tree_row, unit_row_with_code},
};

use super::model::PROVINCE;

const SELECT_WITH_PRESENCE: &str = "SELECT u.code, u.name, u.full_name, u.type_key, u.slug
    FROM (VALUES (1)) anchor(n) LEFT JOIN administrative_units_v2 u ON u.level = ";
const KEEP_MISSING_CATALOG: &str =
    " WHERE u.code IS NOT NULL OR NOT EXISTS (SELECT FROM administrative_units_v2)";

pub(super) async fn generation(pool: &PgPool) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar("SELECT max(id) FROM public.administrative_units_v2")
        .fetch_one(pool)
        .await
}

pub(super) async fn tree_rows(pool: &PgPool) -> Result<Vec<(i16, UnitRow)>, sqlx::Error> {
    sqlx::query(
        "SELECT u.level, u.code, u.name, u.full_name, u.type_key, u.slug
         FROM administrative_units_v2 u LEFT JOIN administrative_units_v2 parent ON parent.id = u.parent_id
         ORDER BY COALESCE(parent.code, u.code), u.level, u.code",
    )
    .try_map(tree_row)
    .fetch_all(pool)
    .await
}

pub(super) async fn list(
    pool: &PgPool,
    filter: &Filter<'_>,
) -> Result<Vec<Option<UnitRow>>, sqlx::Error> {
    let mut query = QueryBuilder::new(SELECT_WITH_PRESENCE);
    query.push_bind(filter.level);
    if let Some(code) = filter.parent_code {
        query
            .push(" AND u.parent_id = (SELECT id FROM administrative_units_v2 WHERE level = 1 AND code = ")
            .push_bind(code)
            .push(")");
    }
    push_filters(&mut query, filter, filter.level == PROVINCE);
    query.push(KEEP_MISSING_CATALOG);
    push_sort(&mut query, filter);
    query.build().try_map(optional_unit).fetch_all(pool).await
}

pub(super) async fn detail(
    pool: &PgPool,
    level: i16,
    code: &str,
) -> Result<Option<Option<UnitRow>>, sqlx::Error> {
    let mut query = QueryBuilder::new(SELECT_WITH_PRESENCE);
    query
        .push_bind(level)
        .push(" AND u.code = ")
        .push_bind(code)
        .push(KEEP_MISSING_CATALOG);
    query
        .build()
        .try_map(optional_unit)
        .fetch_optional(pool)
        .await
}

fn optional_unit(row: PgRow) -> Result<Option<UnitRow>, sqlx::Error> {
    let Some(code) = row.try_get("code")? else {
        return Ok(None);
    };
    unit_row_with_code(&row, code).map(Some)
}

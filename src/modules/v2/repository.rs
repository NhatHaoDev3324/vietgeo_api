use sqlx::{PgPool, Postgres, QueryBuilder, Row, postgres::PgRow};

use crate::modules::catalog::{
    model::{Filter, Locale, UnitRow},
    repository::{push_filters, push_sort, push_unit_fields, tree_row, unit_row_with_code},
};

use super::model::PROVINCE;

const UNITS: &str = "public.administrative_units_v2 u JOIN public.unit_types t ON t.key = u.type";
const KEEP_MISSING_CATALOG: &str =
    " WHERE u.code IS NOT NULL OR NOT EXISTS (SELECT FROM public.administrative_units_v2)";

pub(super) async fn generation(pool: &PgPool) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar("SELECT max(id) FROM public.administrative_units_v2")
        .fetch_one(pool)
        .await
}

pub(super) async fn tree_rows(
    pool: &PgPool,
    locale: Locale,
) -> Result<Vec<(i16, UnitRow)>, sqlx::Error> {
    let mut query = QueryBuilder::new("SELECT u.level, ");
    push_unit_fields(&mut query, locale);
    query
        .push(" FROM ")
        .push(UNITS)
        .push(" ORDER BY COALESCE(u.parent_code, u.code), u.level, u.code");
    query.build().try_map(tree_row).fetch_all(pool).await
}

pub(super) async fn list(
    pool: &PgPool,
    filter: &Filter<'_>,
) -> Result<Vec<Option<UnitRow>>, sqlx::Error> {
    let mut query = select_with_presence(filter.locale);
    query.push_bind(filter.level);
    if let Some(code) = filter.parent_code {
        query.push(" AND u.parent_code = ").push_bind(code);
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
    locale: Locale,
) -> Result<Option<Option<UnitRow>>, sqlx::Error> {
    let mut query = select_with_presence(locale);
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

fn select_with_presence<'args>(locale: Locale) -> QueryBuilder<'args, Postgres> {
    let mut query = QueryBuilder::new("SELECT ");
    push_unit_fields(&mut query, locale);
    query
        .push(" FROM (VALUES (1)) anchor(n) LEFT JOIN (")
        .push(UNITS)
        .push(") ON u.level = ");
    query
}

fn optional_unit(row: PgRow) -> Result<Option<UnitRow>, sqlx::Error> {
    let Some(code) = row.try_get("code")? else {
        return Ok(None);
    };
    unit_row_with_code(&row, code).map(Some)
}

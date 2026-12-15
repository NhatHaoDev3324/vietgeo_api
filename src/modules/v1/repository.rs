use sqlx::{PgPool, QueryBuilder};

use crate::modules::catalog::{
    model::{Filter, Locale, UnitRow},
    repository::{push_filters, push_sort, push_unit_fields, tree_row, unit_row},
};

pub(super) async fn generation(pool: &PgPool) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar("SELECT max(id) FROM public.administrative_units_v1")
        .fetch_one(pool)
        .await
}

const UNITS: &str =
    " FROM public.administrative_units_v1 u JOIN public.unit_types t ON t.key = u.type";

pub(super) async fn tree_rows(
    pool: &PgPool,
    locale: Locale,
) -> Result<Vec<(i16, UnitRow)>, sqlx::Error> {
    let mut query = QueryBuilder::new("SELECT u.level, ");
    push_unit_fields(&mut query, locale);
    query.push(UNITS).push(
        " LEFT JOIN public.administrative_units_v1 district ON district.level = 2 AND district.code = u.parent_code
          ORDER BY COALESCE(district.parent_code, u.parent_code, u.code),
                   CASE u.level WHEN 2 THEN u.code WHEN 3 THEN u.parent_code END NULLS FIRST,
                   u.level, u.code",
    );
    query.build().try_map(tree_row).fetch_all(pool).await
}

pub(super) async fn list(pool: &PgPool, filter: &Filter<'_>) -> Result<Vec<UnitRow>, sqlx::Error> {
    let mut query = QueryBuilder::new("SELECT ");
    push_unit_fields(&mut query, filter.locale);
    query
        .push(UNITS)
        .push(" WHERE u.level = ")
        .push_bind(filter.level);
    if let Some(code) = filter.parent_code {
        if code.len() == 2 {
            query
                .push(
                    " AND u.parent_code IN (SELECT d.code FROM public.administrative_units_v1 d
                    WHERE d.level = 2 AND d.parent_code = ",
                )
                .push_bind(code)
                .push(")");
        } else {
            query.push(" AND u.parent_code = ").push_bind(code);
        }
    }
    push_filters(&mut query, filter, true);
    push_sort(&mut query, filter);
    query.build().try_map(unit_row).fetch_all(pool).await
}

pub(super) async fn detail(
    pool: &PgPool,
    level: i16,
    code: &str,
    locale: Locale,
) -> Result<Option<UnitRow>, sqlx::Error> {
    let mut query = QueryBuilder::new("SELECT ");
    push_unit_fields(&mut query, locale);
    query
        .push(UNITS)
        .push(" WHERE u.level = ")
        .push_bind(level)
        .push(" AND u.code = ")
        .push_bind(code);
    query.build().try_map(unit_row).fetch_optional(pool).await
}

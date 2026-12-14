use sqlx::{PgPool, QueryBuilder};

use crate::modules::catalog::{
    model::{Filter, UnitRow},
    repository::{push_filters, push_sort, tree_row, unit_row},
};

pub(super) async fn generation(pool: &PgPool) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar("SELECT max(id) FROM public.administrative_units_v1")
        .fetch_one(pool)
        .await
}

pub(super) async fn tree_rows(pool: &PgPool) -> Result<Vec<(i16, UnitRow)>, sqlx::Error> {
    sqlx::query(
        "SELECT u.level, u.code, u.name, u.full_name, u.type_key, u.slug
         FROM public.administrative_units_v1 u
         LEFT JOIN public.administrative_units_v1 parent ON parent.id = u.parent_id
         LEFT JOIN public.administrative_units_v1 grandparent ON grandparent.id = parent.parent_id
         ORDER BY COALESCE(grandparent.code, parent.code, u.code),
                  CASE u.level WHEN 2 THEN u.code WHEN 3 THEN parent.code END NULLS FIRST,
                  u.level, u.code",
    )
    .try_map(tree_row)
    .fetch_all(pool)
    .await
}

pub(super) async fn list(pool: &PgPool, filter: &Filter<'_>) -> Result<Vec<UnitRow>, sqlx::Error> {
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
    push_sort(&mut query, filter);
    query.build().try_map(unit_row).fetch_all(pool).await
}

pub(super) async fn detail(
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
    .try_map(unit_row)
    .fetch_optional(pool)
    .await
}

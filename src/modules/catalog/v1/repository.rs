use sqlx::{PgPool, QueryBuilder};

use crate::modules::catalog::{
    model::{Locale, PROVINCE, UnitRow},
    repository::{
        push_alias_slug_filter, push_slug_filter, push_unit_fields, select_snapshot, snapshot_row,
        tree_row, unit_row,
    },
    snapshot::SnapshotRow,
};

pub(in crate::modules::catalog) async fn generation(
    pool: &PgPool,
) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar("SELECT max(id) FROM public.administrative_units_v1")
        .fetch_one(pool)
        .await
}

const UNITS: &str =
    " FROM public.administrative_units_v1 u JOIN public.unit_types t ON t.key = u.type";
const TREE_JOIN_AND_ORDER: &str =
    " LEFT JOIN public.administrative_units_v1 district ON district.level = 2 AND district.code = u.parent_code
          ORDER BY COALESCE(district.parent_code, u.parent_code, u.code) COLLATE \"C\",
                   CASE u.level WHEN 2 THEN u.code WHEN 3 THEN u.parent_code END COLLATE \"C\" NULLS FIRST,
                   u.level, u.code COLLATE \"C\"";

pub(in crate::modules::catalog) async fn tree_rows(
    pool: &PgPool,
    locale: Locale,
) -> Result<Vec<(i16, UnitRow)>, sqlx::Error> {
    let mut query = QueryBuilder::new("SELECT u.level, ");
    push_unit_fields(&mut query, locale);
    query.push(UNITS).push(TREE_JOIN_AND_ORDER);
    query.build().try_map(tree_row).fetch_all(pool).await
}

pub(in crate::modules::catalog) async fn snapshot_rows(
    pool: &PgPool,
    locale: Locale,
) -> Result<Vec<SnapshotRow>, sqlx::Error> {
    let mut query = select_snapshot(locale);
    query.push(UNITS).push(TREE_JOIN_AND_ORDER);
    query.build().try_map(snapshot_row).fetch_all(pool).await
}

pub(in crate::modules::catalog) async fn provinces(
    pool: &PgPool,
    locale: Locale,
) -> Result<Vec<UnitRow>, sqlx::Error> {
    let mut query = QueryBuilder::new("SELECT ");
    push_unit_fields(&mut query, locale);
    query
        .push(UNITS)
        .push(" WHERE u.level = ")
        .push_bind(PROVINCE)
        .push(" ORDER BY u.code COLLATE \"C\"");
    query.build().try_map(unit_row).fetch_all(pool).await
}

pub(in crate::modules::catalog) async fn children_by_code(
    pool: &PgPool,
    parent_level: i16,
    child_level: i16,
    code: &str,
    locale: Locale,
) -> Result<Option<Vec<UnitRow>>, sqlx::Error> {
    let mut query = QueryBuilder::new("SELECT ");
    push_unit_fields(&mut query, locale);
    query
        .push(UNITS)
        .push(" JOIN public.administrative_units_v1 p ON p.level = ")
        .push_bind(parent_level)
        .push(" AND p.code = u.parent_code WHERE u.level = ")
        .push_bind(child_level)
        .push(" AND p.code = ")
        .push_bind(code)
        .push(" ORDER BY u.code COLLATE \"C\"");
    let rows = query.build().try_map(unit_row).fetch_all(pool).await?;
    if !rows.is_empty() {
        return Ok(Some(rows));
    }
    let exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM public.administrative_units_v1 WHERE level = $1 AND code = $2)",
    )
    .bind(parent_level)
    .bind(code)
    .fetch_one(pool)
    .await?;
    Ok(exists.then_some(Vec::new()))
}

pub(in crate::modules::catalog) async fn children_by_slug(
    pool: &PgPool,
    parent_level: i16,
    child_level: i16,
    slug: &str,
    locale: Locale,
) -> Result<Option<Vec<UnitRow>>, sqlx::Error> {
    let mut query = QueryBuilder::new("SELECT ");
    push_unit_fields(&mut query, locale);
    query
        .push(UNITS)
        .push(" JOIN public.administrative_units_v1 p ON p.level = ")
        .push_bind(parent_level)
        .push(" AND p.code = u.parent_code WHERE u.level = ")
        .push_bind(child_level);
    push_alias_slug_filter(&mut query, locale, "p", slug);
    query.push(" ORDER BY u.code COLLATE \"C\"");
    let rows = query.build().try_map(unit_row).fetch_all(pool).await?;
    if !rows.is_empty() {
        return Ok(Some(rows));
    }
    let mut exists = QueryBuilder::new(
        "SELECT EXISTS(SELECT 1 FROM public.administrative_units_v1 u WHERE u.level = ",
    );
    exists.push_bind(parent_level);
    push_slug_filter(&mut exists, locale, slug);
    exists.push(")");
    let exists: bool = exists.build_query_scalar().fetch_one(pool).await?;
    Ok(exists.then_some(Vec::new()))
}

pub(in crate::modules::catalog) async fn path(
    pool: &PgPool,
    level: i16,
    code: &str,
    locale: Locale,
) -> Result<Vec<(i16, UnitRow)>, sqlx::Error> {
    let mut query = QueryBuilder::new(
        "WITH RECURSIVE chain(level, code, parent_code, depth) AS (
            SELECT u0.level, u0.code, u0.parent_code, 0
            FROM public.administrative_units_v1 u0
            WHERE u0.level = ",
    );
    query
        .push_bind(level)
        .push(" AND u0.code = ")
        .push_bind(code)
        .push(
            "
            UNION ALL
            SELECT p.level, p.code, p.parent_code, c.depth + 1
            FROM public.administrative_units_v1 p
            JOIN chain c ON p.code = c.parent_code AND p.level = c.level - 1
        )
        SELECT c.level, ",
        );
    push_unit_fields(&mut query, locale);
    query.push(
        " FROM chain c
          JOIN public.administrative_units_v1 u ON u.level = c.level AND u.code = c.code
          JOIN public.unit_types t ON t.key = u.type
          ORDER BY c.depth",
    );
    query.build().try_map(tree_row).fetch_all(pool).await
}

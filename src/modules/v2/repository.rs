use sqlx::{PgPool, Postgres, QueryBuilder, Row, postgres::PgRow};

use crate::modules::catalog::{
    model::{Filter, Locale, UnitRow},
    repository::{
        push_filters, push_folded_name, push_sort, push_unit_fields, snapshot_row, tree_row,
        unit_row, unit_row_with_code,
    },
    snapshot::SnapshotRow,
};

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
    query.push(" FROM ").push(UNITS).push(
        " ORDER BY COALESCE(u.parent_code, u.code) COLLATE \"C\", u.level, u.code COLLATE \"C\"",
    );
    query.build().try_map(tree_row).fetch_all(pool).await
}

pub(super) async fn snapshot_rows(
    pool: &PgPool,
    locale: Locale,
) -> Result<Vec<SnapshotRow>, sqlx::Error> {
    let mut query = QueryBuilder::new("SELECT u.level, u.parent_code, u.type AS type_key, ");
    push_folded_name(
        &mut query,
        if locale == Locale::Vn {
            "u.name"
        } else {
            "u.name_en"
        },
    );
    query.push(" AS folded_name, ");
    push_unit_fields(&mut query, locale);
    query.push(" FROM ").push(UNITS).push(
        " ORDER BY COALESCE(u.parent_code, u.code) COLLATE \"C\", u.level, u.code COLLATE \"C\"",
    );
    query.build().try_map(snapshot_row).fetch_all(pool).await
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
    push_filters(&mut query, filter);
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

pub(super) async fn detail_by_slug(
    pool: &PgPool,
    level: i16,
    slug: &str,
    locale: Locale,
) -> Result<Vec<UnitRow>, sqlx::Error> {
    let mut query = QueryBuilder::new("SELECT ");
    push_unit_fields(&mut query, locale);
    query
        .push(" FROM ")
        .push(UNITS)
        .push(" WHERE u.level = ")
        .push_bind(level);
    match locale {
        Locale::Vn => {
            query.push(" AND u.slug = ");
            query.push_bind(slug);
        }
        Locale::En => {
            query.push(" AND public.administrative_unit_slug(u.name_en) = ");
            query.push_bind(slug);
        }
    }
    query.push(" ORDER BY u.code COLLATE \"C\"");
    query.build().try_map(unit_row).fetch_all(pool).await
}

pub(super) async fn path(
    pool: &PgPool,
    level: i16,
    code: &str,
    locale: Locale,
) -> Result<Vec<(i16, UnitRow)>, sqlx::Error> {
    let mut query = QueryBuilder::new(
        "WITH RECURSIVE chain(level, code, parent_code, depth) AS (
            SELECT u0.level, u0.code, u0.parent_code, 0
            FROM public.administrative_units_v2 u0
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
            FROM public.administrative_units_v2 p
            JOIN chain c ON p.code = c.parent_code AND p.level = c.level - 1
        )
        SELECT c.level, ",
        );
    push_unit_fields(&mut query, locale);
    query.push(
        " FROM chain c
          JOIN public.administrative_units_v2 u ON u.level = c.level AND u.code = c.code
          JOIN public.unit_types t ON t.key = u.type
          ORDER BY c.depth",
    );
    query.build().try_map(tree_row).fetch_all(pool).await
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

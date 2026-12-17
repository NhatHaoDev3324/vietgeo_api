use sqlx::{PgPool, QueryBuilder};

use crate::modules::catalog::{
    model::{Filter, Locale, UnitRow},
    repository::{
        push_filters, push_folded_name, push_sort, push_unit_fields, snapshot_row, tree_row,
        unit_row,
    },
    snapshot::SnapshotRow,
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
          ORDER BY COALESCE(district.parent_code, u.parent_code, u.code) COLLATE \"C\",
                   CASE u.level WHEN 2 THEN u.code WHEN 3 THEN u.parent_code END COLLATE \"C\" NULLS FIRST,
                   u.level, u.code COLLATE \"C\"",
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
    query.push(UNITS).push(
        " LEFT JOIN public.administrative_units_v1 district ON district.level = 2 AND district.code = u.parent_code
          ORDER BY COALESCE(district.parent_code, u.parent_code, u.code) COLLATE \"C\",
                   CASE u.level WHEN 2 THEN u.code WHEN 3 THEN u.parent_code END COLLATE \"C\" NULLS FIRST,
                   u.level, u.code COLLATE \"C\"",
    );
    query.build().try_map(snapshot_row).fetch_all(pool).await
}

pub(super) async fn list(pool: &PgPool, filter: &Filter<'_>) -> Result<Vec<UnitRow>, sqlx::Error> {
    let mut query = QueryBuilder::new("SELECT ");
    push_unit_fields(&mut query, filter.locale);
    query
        .push(UNITS)
        .push(" WHERE u.level = ")
        .push_bind(filter.level);
    if let Some(code) = filter.parent_code {
        if filter.level == 2 {
            query.push(" AND u.parent_code = ").push_bind(code);
        } else if code.len() == 2 {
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
    push_filters(&mut query, filter);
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

pub(super) async fn detail_by_slug(
    pool: &PgPool,
    level: i16,
    slug: &str,
    locale: Locale,
) -> Result<Vec<UnitRow>, sqlx::Error> {
    let mut query = QueryBuilder::new("SELECT ");
    push_unit_fields(&mut query, locale);
    query.push(UNITS).push(" WHERE u.level = ").push_bind(level);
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

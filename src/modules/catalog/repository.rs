use sqlx::{Postgres, QueryBuilder, Row, postgres::PgRow};

use super::{
    model::{Locale, UnitRow},
    snapshot::SnapshotRow,
};

pub(super) fn unit_row(row: PgRow) -> Result<UnitRow, sqlx::Error> {
    unit_row_with_code(&row, row.try_get("code")?)
}

pub(super) fn unit_row_with_code(row: &PgRow, code: String) -> Result<UnitRow, sqlx::Error> {
    Ok(UnitRow {
        code,
        name: row.try_get("name")?,
        full_name: row.try_get("full_name")?,
        type_label: row.try_get("type")?,
        slug: row.try_get("slug")?,
    })
}

pub(super) fn tree_row(row: PgRow) -> Result<(i16, UnitRow), sqlx::Error> {
    Ok((row.try_get("level")?, unit_row(row)?))
}

pub(super) fn snapshot_row(row: PgRow) -> Result<SnapshotRow, sqlx::Error> {
    Ok(SnapshotRow {
        level: row.try_get("level")?,
        parent_code: row.try_get("parent_code")?,
        unit: unit_row(row)?,
    })
}

fn name_expr(locale: Locale) -> &'static str {
    match locale {
        Locale::Vn => "u.name",
        Locale::En => "u.name_en",
    }
}

fn full_name_expr(locale: Locale) -> &'static str {
    match locale {
        Locale::Vn => "u.full_name",
        Locale::En => {
            "(CASE WHEN u.name_en COLLATE \"C\" ~ '^[0-9]+$'
                THEN COALESCE(t.name_suffix_en, t.label_en) || ' ' || u.name_en
                ELSE u.name_en || ' ' || COALESCE(t.name_suffix_en, t.label_en) END)"
        }
    }
}

pub(in crate::modules) fn unit_fields(locale: Locale) -> [(&'static str, &'static str); 5] {
    let (type_label, slug) = match locale {
        Locale::Vn => ("t.source_label", "u.slug"),
        Locale::En => ("t.label_en", "public.administrative_unit_slug(u.name_en)"),
    };
    [
        ("code", "u.code"),
        ("name", name_expr(locale)),
        ("full_name", full_name_expr(locale)),
        ("type", type_label),
        ("slug", slug),
    ]
}

pub(super) fn push_unit_fields(query: &mut QueryBuilder<'_, Postgres>, locale: Locale) {
    let mut fields = query.separated(", ");
    for (name, expr) in unit_fields(locale) {
        fields
            .push(expr)
            .push_unseparated(" AS ")
            .push_unseparated(name);
    }
}

pub(super) fn select_snapshot(locale: Locale) -> QueryBuilder<'static, Postgres> {
    let mut query = QueryBuilder::new("SELECT u.level, u.parent_code, ");
    push_unit_fields(&mut query, locale);
    query
}

pub(super) fn push_slug_filter<'args>(
    query: &mut QueryBuilder<'args, Postgres>,
    locale: Locale,
    slug: &'args str,
) {
    push_alias_slug_filter(query, locale, "u", slug);
}

pub(super) fn push_alias_slug_filter<'args>(
    query: &mut QueryBuilder<'args, Postgres>,
    locale: Locale,
    alias: &str,
    slug: &'args str,
) {
    match locale {
        Locale::Vn => query.push(" AND ").push(alias).push(".slug = "),
        Locale::En => query
            .push(" AND public.administrative_unit_slug(")
            .push(alias)
            .push(".name_en) = "),
    };
    query.push_bind(slug);
}

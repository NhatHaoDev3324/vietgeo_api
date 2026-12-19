use sqlx::{Postgres, QueryBuilder, Row, postgres::PgRow};

use super::{
    model::{Filter, Locale, Sort, UnitRow},
    snapshot::SnapshotRow,
};

const UPPER_VI: &str = "ÀÁẢÃẠĂẰẮẲẴẶÂẦẤẨẪẬĐÈÉẺẼẸÊỀẾỂỄỆÌÍỈĨỊÒÓỎÕỌÔỒỐỔỖỘƠỜỚỞỠỢÙÚỦŨỤƯỪỨỬỮỰỲÝỶỸỴ";
const LOWER_VI: &str = "àáảãạăằắẳẵặâầấẩẫậđèéẻẽẹêềếểễệìíỉĩịòóỏõọôồốổỗộơờớởỡợùúủũụưừứửữựỳýỷỹỵ";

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
        type_key: row.try_get("type_key")?,
        folded_name: row.try_get("folded_name")?,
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
    let mut query = QueryBuilder::new("SELECT u.level, u.parent_code, u.type AS type_key, ");
    push_folded_name(&mut query, name_expr(locale));
    query.push(" AS folded_name, ");
    push_unit_fields(&mut query, locale);
    query
}

pub(super) fn push_filters<'args>(
    query: &mut QueryBuilder<'args, Postgres>,
    filter: &'args Filter<'_>,
) {
    if let Some(key) = filter.type_key {
        query.push(" AND u.type = ").push_bind(key);
    }
    if let Some(slug) = filter.slug {
        push_slug_filter(query, filter.locale, slug);
    }
}

pub(super) fn push_slug_filter<'args>(
    query: &mut QueryBuilder<'args, Postgres>,
    locale: Locale,
    slug: &'args str,
) {
    query.push(match locale {
        Locale::Vn => " AND u.slug = ",
        Locale::En => " AND public.administrative_unit_slug(u.name_en) = ",
    });
    query.push_bind(slug);
}

pub(super) fn push_sort(query: &mut QueryBuilder<'_, Postgres>, filter: &Filter<'_>) {
    query.push(" ORDER BY ");
    if matches!(filter.sort, Sort::Name) {
        push_folded_name(query, name_expr(filter.locale));
        query.push(", ");
    }
    query.push("u.code COLLATE \"C\"");
}

fn push_folded_name(query: &mut QueryBuilder<'_, Postgres>, column: &'static str) {
    query
        .push("(CASE WHEN ")
        .push(column)
        .push(" COLLATE \"C\" ~ ( '[' || ")
        .push_bind(UPPER_VI)
        .push(" || ']' ) THEN lower(translate(")
        .push(column)
        .push(", ")
        .push_bind(UPPER_VI)
        .push(", ")
        .push_bind(LOWER_VI)
        .push(") COLLATE \"C\") ELSE lower(")
        .push(column)
        .push(" COLLATE \"C\") END COLLATE \"C\")");
}

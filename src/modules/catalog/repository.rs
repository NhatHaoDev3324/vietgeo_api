use sqlx::{Postgres, QueryBuilder, Row, postgres::PgRow};

use super::model::{Filter, Locale, Search, Sort, UnitRow};

const UPPER_VI: &str = "ÀÁẢÃẠĂẰẮẲẴẶÂẦẤẨẪẬĐÈÉẺẼẸÊỀẾỂỄỆÌÍỈĨỊÒÓỎÕỌÔỒỐỔỖỘƠỜỚỞỠỢÙÚỦŨỤƯỪỨỬỮỰỲÝỶỸỴ";
const LOWER_VI: &str = "àáảãạăằắẳẵặâầấẩẫậđèéẻẽẹêềếểễệìíỉĩịòóỏõọôồốổỗộơờớởỡợùúủũụưừứửữựỳýỷỹỵ";

pub(in crate::modules) fn unit_row(row: PgRow) -> Result<UnitRow, sqlx::Error> {
    unit_row_with_code(&row, row.try_get("code")?)
}

pub(in crate::modules) fn unit_row_with_code(
    row: &PgRow,
    code: String,
) -> Result<UnitRow, sqlx::Error> {
    Ok(UnitRow {
        code,
        name: row.try_get("name")?,
        full_name: row.try_get("full_name")?,
        type_label: row.try_get("type")?,
        slug: row.try_get("slug")?,
    })
}

pub(in crate::modules) fn tree_row(row: PgRow) -> Result<(i16, UnitRow), sqlx::Error> {
    Ok((row.try_get("level")?, unit_row(row)?))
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

pub(in crate::modules) fn push_unit_fields(query: &mut QueryBuilder<'_, Postgres>, locale: Locale) {
    let mut fields = query.separated(", ");
    for (name, expr) in unit_fields(locale) {
        fields
            .push(expr)
            .push_unseparated(" AS ")
            .push_unseparated(name);
    }
}

pub(in crate::modules) fn push_filters<'args>(
    query: &mut QueryBuilder<'args, Postgres>,
    filter: &'args Filter<'_>,
    match_short_name: bool,
) {
    if let Some(key) = filter.type_key {
        query.push(" AND u.type = ").push_bind(key);
    }
    match &filter.search {
        Some(Search::Code(code)) => {
            query.push(" AND u.code = ").push_bind(*code);
        }
        Some(Search::Name(name)) => {
            query.push(" AND (");
            if match_short_name {
                push_name_match(query, name_expr(filter.locale), name);
                query.push(" OR ");
            }
            push_name_match(query, full_name_expr(filter.locale), name);
            query.push(")");
        }
        None => {}
    }
}

pub(in crate::modules) fn push_sort(query: &mut QueryBuilder<'_, Postgres>, filter: &Filter<'_>) {
    query.push(" ORDER BY ");
    if matches!(filter.sort, Sort::Name) {
        push_folded_name(query, name_expr(filter.locale));
        query.push(", ");
    }
    query.push("u.code");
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

fn push_name_match<'args>(
    query: &mut QueryBuilder<'args, Postgres>,
    column: &'static str,
    folded: &'args str,
) {
    query.push("strpos(");
    push_folded_name(query, column);
    query.push(", ").push_bind(folded).push(") > 0");
}

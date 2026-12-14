use sqlx::{Postgres, QueryBuilder, Row, postgres::PgRow};

use super::model::{Filter, Search, Sort, UnitRow};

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
        type_key: row.try_get("type_key")?,
        slug: row.try_get("slug")?,
    })
}

pub(in crate::modules) fn tree_row(row: PgRow) -> Result<(i16, UnitRow), sqlx::Error> {
    Ok((row.try_get("level")?, unit_row(row)?))
}

pub(in crate::modules) fn push_filters<'args>(
    query: &mut QueryBuilder<'args, Postgres>,
    filter: &'args Filter<'_>,
    match_short_name: bool,
) {
    if let Some(key) = filter.type_key {
        query.push(" AND u.type_key = ").push_bind(key);
    }
    match &filter.search {
        Some(Search::Code(code)) => {
            query.push(" AND u.code = ").push_bind(*code);
        }
        Some(Search::Name(name)) => {
            query.push(" AND (");
            if match_short_name {
                push_name_match(query, "u.name", name);
                query.push(" OR ");
            }
            push_name_match(query, "u.full_name", name);
            query.push(")");
        }
        None => {}
    }
}

pub(in crate::modules) fn push_sort(query: &mut QueryBuilder<'_, Postgres>, filter: &Filter<'_>) {
    query.push(" ORDER BY ");
    if matches!(filter.sort, Sort::Name) {
        push_folded_name(query, "u.name");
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

use sqlx::{Postgres, QueryBuilder};

const UPPER_VI: &str = "ÀÁẢÃẠĂẰẮẲẴẶÂẦẤẨẪẬĐÈÉẺẼẸÊỀẾỂỄỆÌÍỈĨỊÒÓỎÕỌÔỒỐỔỖỘƠỜỚỞỠỢÙÚỦŨỤƯỪỨỬỮỰỲÝỶỸỴ";
const LOWER_VI: &str = "àáảãạăằắẳẵặâầấẩẫậđèéẻẽẹêềếểễệìíỉĩịòóỏõọôồốổỗộơờớởỡợùúủũụưừứửữựỳýỷỹỵ";

/// Fold ASCII and Vietnamese consistently on PostgreSQL installations using locale C.
pub(super) fn push_folded_name(query: &mut QueryBuilder<'_, Postgres>, column: &'static str) {
    query
        .push("lower(translate(")
        .push(column)
        .push(", ")
        .push_bind(UPPER_VI)
        .push(", ")
        .push_bind(LOWER_VI)
        .push(") COLLATE \"C\")");
}

/// `column` is a trusted constant from a repository, never a request parameter.
pub(super) fn push_name_match<'args>(
    query: &mut QueryBuilder<'args, Postgres>,
    column: &'static str,
    folded: &'args str,
) {
    query.push("strpos(");
    push_folded_name(query, column);
    query.push(", ").push_bind(folded).push(") > 0");
}

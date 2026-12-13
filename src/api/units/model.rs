use crate::api::query::Search;

pub(super) struct UnitRow {
    pub code: String,
    pub name: String,
    pub full_name: String,
}

#[derive(Clone, Copy)]
pub(super) enum Sort {
    Code,
    Name,
}

pub(super) struct Filter<'a> {
    pub level: i16,
    pub parent_code: Option<&'a str>,
    pub type_key: Option<&'a str>,
    pub search: Option<Search<'a>>,
    pub sort: Sort,
}

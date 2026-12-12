use serde::Serialize;

use crate::api::query::Search;

#[derive(Clone, Copy, Serialize)]
pub(super) enum Sort {
    Code,
    Name,
}

#[derive(Serialize)]
pub(super) struct Filter<'a> {
    pub level: i16,
    pub parent_code: Option<&'a str>,
    pub type_key: Option<&'a str>,
    pub search: Option<Search<'a>>,
    pub sort: Sort,
}

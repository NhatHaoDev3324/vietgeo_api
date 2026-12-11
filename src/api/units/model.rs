use serde::Serialize;

use crate::api::query::Search;

#[derive(Clone, Copy, Serialize)]
pub(super) enum Sort {
    Code,
    Name,
}

pub(super) struct Filter<'a> {
    pub level: Option<i16>,
    pub parent_code: Option<&'a str>,
    pub type_key: Option<&'a str>,
    pub search: Option<Search<'a>>,
    pub sort: Sort,
}

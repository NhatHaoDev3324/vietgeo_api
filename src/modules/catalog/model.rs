use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize, Serialize)]
pub(in crate::modules) struct UnitRow {
    pub code: String,
    pub name: String,
    pub full_name: String,
    #[serde(rename = "type")]
    pub type_label: String,
    pub slug: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::modules) enum Locale {
    Vn,
    En,
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub(in crate::modules) enum Sort {
    Code,
    Name,
}

pub(in crate::modules) struct Filter<'a> {
    pub level: i16,
    pub locale: Locale,
    pub parent_code: Option<&'a str>,
    pub(in crate::modules) type_key: Option<&'a str>,
    pub(in crate::modules) slug: Option<&'a str>,
    pub(in crate::modules) sort: Sort,
}

impl Filter<'_> {
    pub(in crate::modules) fn is_default(&self) -> bool {
        self.parent_code.is_none()
            && self.type_key.is_none()
            && self.slug.is_none()
            && matches!(self.sort, Sort::Code)
    }
}

#[cfg(test)]
pub(in crate::modules) fn test_tree_rows(levels: &[i16]) -> Vec<(i16, UnitRow)> {
    levels
        .iter()
        .map(|&level| {
            (
                level,
                UnitRow {
                    code: "01".into(),
                    name: "Test".into(),
                    full_name: "Test".into(),
                    type_label: "Tỉnh".into(),
                    slug: "test".into(),
                },
            )
        })
        .collect()
}

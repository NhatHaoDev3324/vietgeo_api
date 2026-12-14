use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::modules) struct ListQuery {
    pub(super) level: Option<i16>,
    pub(super) parent_code: Option<String>,
    #[serde(rename = "type")]
    pub(super) type_key: Option<String>,
    pub(super) q: Option<String>,
    pub(super) sort: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::modules) struct NoQuery {}

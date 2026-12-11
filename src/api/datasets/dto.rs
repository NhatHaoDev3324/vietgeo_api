use serde::{Deserialize, Serialize};

use crate::{
    api::query::Page,
    dataset::{UnitDiff, diff::ClaimCounts, models::Counts},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ListQuery {
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DetailQuery {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ChangesQuery {
    pub from: String,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Deserialize, Serialize)]
pub(super) struct Metadata {
    pub version: String,
    pub active: bool,
    pub format_version: String,
    pub source_repository_url: String,
    pub source_url: String,
    pub license: String,
    pub attribution: String,
    pub built_on: String,
    pub law_coverage_through: String,
    pub effective_on: Option<String>,
    pub effective_source_url: Option<String>,
    pub sha256: String,
    pub imported_at: String,
}

#[derive(Serialize)]
pub(super) struct Changes {
    pub from: String,
    pub to: String,
    pub counts: Counts,
    pub mapping_counts: ClaimCounts,
    #[serde(flatten)]
    pub page: Page<UnitDiff>,
}

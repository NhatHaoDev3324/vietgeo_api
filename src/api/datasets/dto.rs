use serde::{Deserialize, Serialize};

use crate::{
    api::query::Page,
    dataset::{diff::ClaimCounts, models::Counts},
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
    pub page: Page<Change>,
}

#[derive(Deserialize, Serialize)]
pub(super) struct Change {
    level: i16,
    code: String,
    kind: ChangeKind,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum ChangeKind {
    Added,
    Changed,
    Absent,
}

// At most 4096 ASCII records with 2- or 5-digit codes fit under the cache's 256 KiB
// value limit. For larger pairs cache only aggregate counts and fetch pages on demand.
pub(super) const COMPLETE_DIFF_LIMIT: i32 = 4096;

#[derive(Deserialize, Serialize)]
pub(super) struct Comparison {
    #[serde(with = "CountsWire")]
    pub counts: Counts,
    pub mapping_counts: ClaimCounts,
    // None means the comparison is too large to store all its items in Redis.
    pub items: Option<Vec<Change>>,
}

#[derive(Deserialize, Serialize)]
#[serde(remote = "Counts")]
struct CountsWire {
    added: i32,
    changed: i32,
    absent: i32,
    unchanged: i32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn largest_complete_diff_fits_cache_value_limit() {
        let comparison = Comparison {
            counts: Counts {
                changed: COMPLETE_DIFF_LIMIT,
                ..Counts::default()
            },
            mapping_counts: ClaimCounts {
                added: usize::MAX,
                absent: usize::MAX,
            },
            items: Some(
                (0..COMPLETE_DIFF_LIMIT)
                    .map(|i| Change {
                        level: 2,
                        code: format!("{i:05}"),
                        kind: ChangeKind::Changed,
                    })
                    .collect(),
            ),
        };

        let payload = serde_json::to_vec(&comparison).unwrap();
        assert!(payload.len() <= 256 * 1024, "{} bytes", payload.len());
    }
}

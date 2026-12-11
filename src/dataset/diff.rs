use std::collections::{HashMap, HashSet};

use serde::Serialize;
use sqlx::PgConnection;

use crate::database::repositories;

use super::models::{ClaimIdentity, Counts, CurrentUnit, MappingKey, UnitDiff};

#[derive(Serialize)]
pub(crate) struct ClaimCounts {
    pub added: usize,
    pub absent: usize,
}

pub(super) fn units(previous: &[CurrentUnit], next: &[CurrentUnit]) -> (Counts, Vec<UnitDiff>) {
    let mut previous: HashMap<_, _> = previous
        .iter()
        .map(|unit| ((unit.level(), unit.code.as_str()), unit))
        .collect();
    let mut counts = Counts::default();
    let mut diffs = Vec::new();
    for unit in next {
        let level = unit.level();
        let kind = match previous.remove(&(level, unit.code.as_str())) {
            None => {
                counts.added += 1;
                "added"
            }
            Some(old) if !unit.same_payload(old) => {
                counts.changed += 1;
                "changed"
            }
            Some(_) => {
                counts.unchanged += 1;
                continue;
            }
        };
        diffs.push(UnitDiff {
            level,
            code: unit.code.clone(),
            kind,
        });
    }
    counts.absent = previous.len() as i32;
    diffs.extend(previous.into_keys().map(|(level, code)| UnitDiff {
        level,
        code: code.into(),
        kind: "absent",
    }));
    diffs.sort_unstable_by(|left, right| {
        (left.level, left.code.as_str()).cmp(&(right.level, right.code.as_str()))
    });
    (counts, diffs)
}

pub(super) fn claims<'a>(
    previous: &'a [MappingKey],
    next: impl Iterator<Item = ClaimIdentity<'a>>,
) -> ClaimCounts {
    let mut previous: HashSet<_> = previous.iter().map(MappingKey::identity).collect();
    let added = next.filter(|key| !previous.remove(key)).count();
    ClaimCounts {
        added,
        absent: previous.len(),
    }
}

pub(crate) async fn between_versions(
    conn: &mut PgConnection,
    from: i64,
    to: i64,
) -> Result<(Counts, Vec<UnitDiff>, ClaimCounts), sqlx::Error> {
    if from == to {
        let unchanged = sqlx::query_scalar("SELECT count(*)::integer FROM administrative_units WHERE dataset_version_id = $1 AND catalog = 'current'")
            .bind(from).fetch_one(conn).await?;
        return Ok((
            Counts {
                unchanged,
                ..Counts::default()
            },
            Vec::new(),
            ClaimCounts {
                added: 0,
                absent: 0,
            },
        ));
    }
    let (before_units, before_mappings) = repositories::snapshot(conn, from).await?;
    let (after_units, after_mappings) = repositories::snapshot(conn, to).await?;
    let (counts, diffs) = units(&before_units, &after_units);
    Ok((
        counts,
        diffs,
        claims(
            &before_mappings,
            after_mappings.iter().map(MappingKey::identity),
        ),
    ))
}

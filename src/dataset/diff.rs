use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::models::{ClaimIdentity, Counts, CurrentUnit, MappingKey, UnitDiff};

#[derive(Deserialize, Serialize)]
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

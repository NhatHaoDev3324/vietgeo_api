mod response_cache;
mod store;

#[cfg(test)]
mod store_tests;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::response::ApiError;

use super::{
    dto::CatalogJson,
    model::{Filter, Sort, UnitRow, V1_DISTRICT, V1_WARD},
};

use response_cache::ResponseCache;
pub(super) use response_cache::ResponseKey;
pub(crate) use store::SnapshotStore;

pub(super) struct SnapshotRow {
    pub level: i16,
    pub parent_code: Option<String>,
    pub type_key: String,
    pub folded_name: String,
    pub unit: UnitRow,
}

pub(super) struct CatalogSnapshot {
    rows: Vec<SnapshotRow>,
    by_level: HashMap<i16, Vec<usize>>,
    by_parent: HashMap<String, Vec<usize>>,
    ward_by_province: HashMap<String, Vec<usize>>,
    by_slug: HashMap<i16, HashMap<String, Vec<usize>>>,
    by_type: HashMap<i16, HashMap<String, Vec<usize>>>,
    by_code: HashMap<i16, HashMap<String, usize>>,
    ancestors: Vec<Vec<(i16, usize)>>,
    response_cache: ResponseCache,
}

impl CatalogSnapshot {
    fn new(rows: Vec<SnapshotRow>) -> Self {
        let mut by_level: HashMap<i16, Vec<usize>> = HashMap::new();
        let mut by_parent: HashMap<String, Vec<usize>> = HashMap::new();
        let mut ward_by_province: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_slug: HashMap<i16, HashMap<String, Vec<usize>>> = HashMap::new();
        let mut by_type: HashMap<i16, HashMap<String, Vec<usize>>> = HashMap::new();
        let mut by_code: HashMap<i16, HashMap<String, usize>> = HashMap::new();
        let mut ancestors: Vec<Vec<(i16, usize)>> = Vec::with_capacity(rows.len());

        for (index, row) in rows.iter().enumerate() {
            by_level.entry(row.level).or_default().push(index);
            if let Some(parent) = row.parent_code.as_deref() {
                by_parent.entry(parent.to_owned()).or_default().push(index);
            }

            if row.level == V1_WARD
                && let Some(parent) = row.parent_code.as_deref()
                && let Some(&district) = by_code
                    .get(&V1_DISTRICT)
                    .and_then(|codes| codes.get(parent))
                && let Some(province) = rows[district].parent_code.as_deref()
            {
                ward_by_province
                    .entry(province.to_owned())
                    .or_default()
                    .push(index);
            }
            by_slug
                .entry(row.level)
                .or_default()
                .entry(row.unit.slug.clone())
                .or_default()
                .push(index);
            by_type
                .entry(row.level)
                .or_default()
                .entry(row.type_key.clone())
                .or_default()
                .push(index);
            by_code
                .entry(row.level)
                .or_default()
                .insert(row.unit.code.clone(), index);

            let mut chain = vec![(row.level, index)];
            if let Some(parent) = row.parent_code.as_deref()
                && let Some(&parent_index) = by_code
                    .get(&(row.level - 1))
                    .and_then(|codes| codes.get(parent))
                && let Some(parent_chain) = ancestors.get(parent_index)
            {
                chain.extend_from_slice(parent_chain);
            }
            ancestors.push(chain);
        }

        Self {
            rows,
            by_level,
            by_parent,
            ward_by_province,
            by_slug,
            by_type,
            by_code,
            ancestors,
            response_cache: ResponseCache::default(),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub(super) fn tree_rows(&self) -> impl ExactSizeIterator<Item = (i16, &UnitRow)> {
        self.rows.iter().map(|row| (row.level, &row.unit))
    }

    pub(super) fn list(&self, filter: &Filter<'_>) -> Vec<&UnitRow> {
        let level_indices: &[usize] = self.by_level.get(&filter.level).map_or(&[], Vec::as_slice);

        let mut candidates: Option<Vec<usize>> = None;
        if let Some(parent) = filter.parent_code {
            let empty: &[usize] = &[];
            let parent_indices: &[usize] = if filter.level == V1_WARD && parent.len() == 2 {
                self.ward_by_province
                    .get(parent)
                    .map_or(empty, Vec::as_slice)
            } else {
                self.by_parent.get(parent).map_or(empty, Vec::as_slice)
            };
            candidates = Some(intersect(
                candidates.as_deref().unwrap_or(level_indices),
                parent_indices,
            ));
        }
        if let Some(type_key) = filter.type_key {
            let empty: &[usize] = &[];
            let type_indices = self
                .by_type
                .get(&filter.level)
                .and_then(|types| types.get(type_key))
                .map_or(empty, Vec::as_slice);
            candidates = Some(intersect(
                candidates.as_deref().unwrap_or(level_indices),
                type_indices,
            ));
        }
        if let Some(slug) = filter.slug {
            let empty: &[usize] = &[];
            let slug_indices = self
                .by_slug
                .get(&filter.level)
                .and_then(|slugs| slugs.get(slug))
                .map_or(empty, Vec::as_slice);
            candidates = Some(intersect(
                candidates.as_deref().unwrap_or(level_indices),
                slug_indices,
            ));
        }

        let mut indices = candidates.unwrap_or_else(|| level_indices.to_vec());
        match filter.sort {
            Sort::Code => {
                indices.sort_by(|&a, &b| self.rows[a].unit.code.cmp(&self.rows[b].unit.code))
            }
            Sort::Name => indices.sort_by(|&a, &b| {
                self.rows[a]
                    .folded_name
                    .cmp(&self.rows[b].folded_name)
                    .then_with(|| self.rows[a].unit.code.cmp(&self.rows[b].unit.code))
            }),
        }

        indices
            .into_iter()
            .map(|index| &self.rows[index].unit)
            .collect()
    }

    pub(super) fn detail_code(&self, level: i16, code: &str) -> Option<&UnitRow> {
        self.by_code
            .get(&level)
            .and_then(|codes| codes.get(code))
            .map(|&index| &self.rows[index].unit)
    }

    pub(super) fn detail_slug(&self, level: i16, slug: &str) -> Vec<&UnitRow> {
        let Some(indices) = self.by_slug.get(&level).and_then(|slugs| slugs.get(slug)) else {
            return Vec::new();
        };
        let mut sorted = indices.clone();
        sorted.sort_by(|&a, &b| self.rows[a].unit.code.cmp(&self.rows[b].unit.code));
        sorted
            .into_iter()
            .map(|index| &self.rows[index].unit)
            .collect()
    }

    pub(super) fn path(&self, level: i16, code: &str) -> Vec<(i16, &UnitRow)> {
        let Some(&index) = self.by_code.get(&level).and_then(|codes| codes.get(code)) else {
            return Vec::new();
        };
        self.ancestors[index]
            .iter()
            .map(|&(row_level, row_index)| (row_level, &self.rows[row_index].unit))
            .collect()
    }

    pub(super) fn json<T: Serialize>(
        &self,
        key: ResponseKey,
        load: impl FnOnce() -> Result<T, ApiError>,
    ) -> Result<(CatalogJson, bool), ApiError> {
        self.response_cache.get_or_encode(key, load)
    }
}

fn intersect(base: &[usize], other: &[usize]) -> Vec<usize> {
    if base.is_empty() || other.is_empty() {
        return Vec::new();
    }
    let other: HashSet<usize> = other.iter().copied().collect();
    base.iter()
        .copied()
        .filter(|index| other.contains(index))
        .collect()
}

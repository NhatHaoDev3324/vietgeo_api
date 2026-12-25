mod response_cache;
mod store;

#[cfg(test)]
mod store_tests;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use serde::Serialize;

use crate::response::ApiError;

use super::{dto::CatalogJson, model::UnitRow};

use response_cache::ResponseCache;
pub(super) use response_cache::ResponseKey;
pub(crate) use store::SnapshotStore;

pub(super) struct SnapshotRow {
    pub level: i16,
    pub parent_code: Option<String>,
    pub unit: UnitRow,
}

pub(super) struct CatalogSnapshot {
    rows: Vec<SnapshotRow>,
    by_slug: HashMap<i16, HashMap<String, Vec<usize>>>,
    by_code: HashMap<i16, HashMap<String, usize>>,
    children: HashMap<usize, Vec<usize>>,
    ancestors: Vec<Vec<(i16, usize)>>,
    response_cache: ResponseCache,
}

impl CatalogSnapshot {
    fn new(rows: Vec<SnapshotRow>) -> Self {
        let mut by_slug: HashMap<i16, HashMap<String, Vec<usize>>> = HashMap::new();
        let mut by_code: HashMap<i16, HashMap<String, usize>> = HashMap::new();

        for (index, row) in rows.iter().enumerate() {
            by_slug
                .entry(row.level)
                .or_default()
                .entry(row.unit.slug.clone())
                .or_default()
                .push(index);
            by_code
                .entry(row.level)
                .or_default()
                .insert(row.unit.code.clone(), index);
        }

        let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut ancestors: Vec<Vec<(i16, usize)>> = Vec::with_capacity(rows.len());
        for (index, row) in rows.iter().enumerate() {
            let parent_index = row.parent_code.as_deref().and_then(|parent| {
                by_code
                    .get(&(row.level - 1))
                    .and_then(|codes| codes.get(parent))
                    .copied()
            });
            if let Some(parent_index) = parent_index {
                children.entry(parent_index).or_default().push(index);
            }
            let mut chain = vec![(row.level, index)];
            if let Some(parent_index) = parent_index
                && let Some(parent_chain) = ancestors.get(parent_index)
            {
                chain.extend_from_slice(parent_chain);
            }
            ancestors.push(chain);
        }

        Self {
            rows,
            by_slug,
            by_code,
            children,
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

    fn sorted_children(&self, parent_index: usize) -> Vec<&UnitRow> {
        let mut children: Vec<&UnitRow> = self
            .children
            .get(&parent_index)
            .into_iter()
            .flatten()
            .map(|&index| &self.rows[index].unit)
            .collect();
        children.sort_by(|left, right| left.code.cmp(&right.code));
        children
    }

    pub(super) fn children_code(&self, level: i16, code: &str) -> Option<Vec<&UnitRow>> {
        let &index = self.by_code.get(&level)?.get(code)?;
        Some(self.sorted_children(index))
    }

    pub(super) fn children_slug(&self, level: i16, slug: &str) -> Option<Vec<&UnitRow>> {
        let parents = self.by_slug.get(&level)?.get(slug)?;
        let mut children: Vec<&UnitRow> = parents
            .iter()
            .flat_map(|&parent_index| self.sorted_children(parent_index))
            .collect();
        children.sort_by(|left, right| left.code.cmp(&right.code));
        Some(children)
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

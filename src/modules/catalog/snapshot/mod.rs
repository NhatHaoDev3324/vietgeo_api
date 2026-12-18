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

/// Một dòng snapshot, kèm khóa cha, khóa loại và tên đã chuẩn hóa để lọc/sắp xếp.
pub(super) struct SnapshotRow {
    pub level: i16,
    pub parent_code: Option<String>,
    pub type_key: String,
    pub folded_name: String,
    pub unit: UnitRow,
}

/// Toàn bộ danh mục của MỘT locale tại MỘT generation, giữ nguyên thứ tự cây
/// từ SQL (`tree_rows` trả đúng thứ tự truy vấn, không sắp xếp lại). Không
/// thay đổi sau khi tạo; các request đồng thời đọc chung qua `Arc`.
///
/// Cache JSON nằm trong chính snapshot nên giới hạn 16 MiB / 128 entry áp
/// dụng riêng cho từng snapshot, và khóa phản hồi không cần dataset/locale.
pub(super) struct CatalogSnapshot {
    rows: Vec<SnapshotRow>,
    /// Chỉ mục theo cấp, giữ thứ tự của `rows` trước khi lọc và sắp xếp.
    by_level: HashMap<i16, Vec<usize>>,
    /// Chỉ mục cha trực tiếp, khóa là mã cha (tỉnh không có cha nên không có
    /// mặt trong chỉ mục này).
    by_parent: HashMap<String, Vec<usize>>,
    /// Chỉ mục riêng cho ward lịch sử cấp 3: khóa là mã TỈNH 2 chữ số, giá trị
    /// là các ward có `district.parent_code` đúng bằng tỉnh đó. Cần vì khi lọc
    /// ward lịch sử theo tỉnh cha, `parent_code` của ward là mã huyện 3 chữ
    /// số nên không khớp trực tiếp.
    ward_by_province: HashMap<String, Vec<usize>>,
    by_slug: HashMap<i16, HashMap<String, Vec<usize>>>,
    by_type: HashMap<i16, HashMap<String, Vec<usize>>>,
    /// `(cấp, mã) -> vị trí trong rows`; dùng cho detail, path và tra cha.
    by_code: HashMap<i16, HashMap<String, usize>>,
    /// Chuỗi tổ tiên `[mình, cha, ông nội, ...]` của từng dòng, dựng sẵn theo
    /// thứ tự con→cha (giống `ORDER BY depth` của truy vấn đệ quy trong SQL).
    ancestors: Vec<Vec<(i16, usize)>>,
    response_cache: ResponseCache,
}

impl CatalogSnapshot {
    /// Nhận các dòng theo thứ tự SQL gốc và dựng toàn bộ chỉ mục một lần.
    /// Thứ tự cây SQL đảm bảo cha xuất hiện trước con nên chỉ mục cha và
    /// chuỗi tổ tiên chỉ cần tra cứu các dòng đã xử lý.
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
            // Ward lịch sử cấp 3: tra huyện cha (đã có trong by_code vì cây
            // SQL đi trước con) rồi ghi ward vào chỉ mục theo tỉnh của huyện.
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

            // Chuỗi tổ tiên: chỉ cần nối vào chuỗi của cha đã dựng xong.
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

    /// Toàn bộ cây theo thứ tự SQL gốc (tỉnh, rồi huyện, rồi ward).
    pub(super) fn tree_rows(&self) -> impl ExactSizeIterator<Item = (i16, &UnitRow)> {
        self.rows.iter().map(|row| (row.level, &row.unit))
    }

    /// Danh sách theo bộ lọc: luôn lọc theo cấp; cha trực tiếp (ngoại lệ ward
    /// lịch sử nhận mã tỉnh 2 chữ số qua `ward_by_province`); `type_key` và
    /// `slug` là điều kiện AND; sắp xếp theo `sort`.
    pub(super) fn list(&self, filter: &Filter<'_>) -> Vec<&UnitRow> {
        // Chỉ số cấp luôn là nền để không bao giờ lọt dòng khác cấp.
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

    /// Tra theo mã duy nhất trong một cấp; mã không tồn tại trả `None`.
    pub(super) fn detail_code(&self, level: i16, code: &str) -> Option<&UnitRow> {
        self.by_code
            .get(&level)
            .and_then(|codes| codes.get(code))
            .map(|&index| &self.rows[index].unit)
    }

    /// Tra theo slug trong một cấp; một slug có thể trùng nhiều đơn vị nên
    /// trả về danh sách đã sắp xếp theo mã tăng dần.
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

    /// Đường đi từ đơn vị gốc ngược lên tỉnh theo thứ tự con→cha (ward →
    /// huyện → tỉnh), tương đương `ORDER BY depth` của truy vấn đệ quy trong
    /// SQL. Dùng bảng `ancestors` dựng sẵn, không duyệt lại cây.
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

/// Giao hai chỉ số cấp theo thứ tự gốc; giữ thứ tự của `base`.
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

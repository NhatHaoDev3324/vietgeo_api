use std::{
    collections::{HashMap, HashSet},
    future::Future,
    sync::{Arc, Mutex},
    time::Duration,
};

use serde::Serialize;
use tokio::time::Instant;

use super::cache::CatalogJson;
use super::model::{Filter, Locale, Sort, UnitRow};
use crate::response::ApiError;

// ---------------------------------------------------------------------------
// Kiểu cơ bản của snapshot
// ---------------------------------------------------------------------------

/// Bộ dữ liệu danh mục; mỗi dataset một entry cache riêng trong store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::modules) enum Dataset {
    Historical,
    Current,
}

impl Dataset {
    fn as_index(self) -> usize {
        match self {
            Self::Historical => 0,
            Self::Current => 1,
        }
    }
}

/// Một dòng đơn vị hành chính trong snapshot, kèm quan hệ cây để dựng lại
/// cha/con mà không cần truy vấn DB. `parent_code` rỗng ở cấp tỉnh.
///
/// Snapshot nhận quyền sở hữu các dòng từ loader nên không cần `Clone` ở
/// đây (tránh phụ thuộc `UnitRow: Clone` ở `model.rs`).
pub(in crate::modules) struct SnapshotRow {
    pub level: i16,
    pub parent_code: Option<String>,
    /// Khóa loại kỹ thuật (vd `ward`, `district`), không phải nhãn hiển thị.
    pub type_key: String,
    /// Tên đã chuyển hoa thường tiếng Việt về chữ thường, do PostgreSQL tính.
    pub folded_name: String,
    pub unit: UnitRow,
}

/// Khóa định danh một phản hồi JSON. Mọi tham số ảnh hưởng tới kết quả đều
/// nằm trong khóa; dataset + locale là ngầm định theo snapshot sở hữu cache.
///
// `sort` so sánh bằng `Sort: PartialEq` (model.rs đã derive đầy đủ).
#[derive(Clone, Hash, PartialEq, Eq)]
pub(in crate::modules) enum ResponseKey {
    /// Cây danh mục; `get` phân biệt request trả nguyên liệu gốc.
    Tree { get: bool },
    List {
        get: bool,
        level: i16,
        parent_code: Option<String>,
        type_key: Option<String>,
        slug: Option<String>,
        sort: Sort,
    },
    /// Tra theo mã hoặc slug; phân biệt bằng nội dung `value`.
    Detail { level: i16, value: String },
    /// Đường đi cha→con; `code` là mã đơn vị gốc.
    Path { level: i16, code: String },
}

// ---------------------------------------------------------------------------
// Snapshot bất biến
// ---------------------------------------------------------------------------

/// Toàn bộ danh mục của MỘT locale tại MỘT generation, giữ nguyên thứ tự cây
/// từ SQL (`tree_rows` trả đúng thứ tự truy vấn, không sắp xếp lại). Không
/// thay đổi sau khi tạo; các request đồng thời đọc chung qua `Arc`.
///
/// Cache JSON nằm trong chính snapshot nên giới hạn 16 MiB / 128 entry áp
/// dụng riêng cho từng snapshot, và khóa phản hồi không cần dataset/locale.
pub(in crate::modules) struct CatalogSnapshot {
    rows: Vec<SnapshotRow>,
    /// Chỉ mục theo cấp; thứ tự chỉ mục bằng thứ tự `rows` nên `list()` mặc
    /// định không cần sắp xếp lại.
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
    json_cache: Mutex<JsonCache>,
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
            if row.level == 3
                && let Some(parent) = row.parent_code.as_deref()
                && let Some(&district) = by_code.get(&2).and_then(|codes| codes.get(parent))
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
            json_cache: Mutex::new(JsonCache::new()),
        }
    }

    pub(in crate::modules) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Toàn bộ cây theo thứ tự SQL gốc (tỉnh, rồi huyện, rồi ward).
    pub(in crate::modules) fn tree_rows(&self) -> Vec<(i16, &UnitRow)> {
        self.rows.iter().map(|row| (row.level, &row.unit)).collect()
    }

    /// Danh sách theo bộ lọc: luôn lọc theo cấp; cha trực tiếp (ngoại lệ ward
    /// lịch sử nhận mã tỉnh 2 chữ số qua `ward_by_province`); `type_key` và
    /// `slug` là điều kiện AND; sắp xếp theo `sort`.
    pub(in crate::modules) fn list(&self, filter: &Filter<'_>) -> Vec<&UnitRow> {
        // Chỉ số cấp luôn là nền để không bao giờ lọt dòng khác cấp.
        let level_indices: &[usize] = self.by_level.get(&filter.level).map_or(&[], Vec::as_slice);

        let mut candidates: Option<Vec<usize>> = None;
        if let Some(parent) = filter.parent_code {
            let empty: &[usize] = &[];
            let parent_indices: &[usize] = if filter.level == 3 && parent.len() == 2 {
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
    pub(in crate::modules) fn detail_code(&self, level: i16, code: &str) -> Option<&UnitRow> {
        self.by_code
            .get(&level)
            .and_then(|codes| codes.get(code))
            .map(|&index| &self.rows[index].unit)
    }

    /// Tra theo slug trong một cấp; một slug có thể trùng nhiều đơn vị nên
    /// trả về danh sách đã sắp xếp theo mã tăng dần.
    pub(in crate::modules) fn detail_slug(&self, level: i16, slug: &str) -> Vec<&UnitRow> {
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
    pub(in crate::modules) fn path(&self, level: i16, code: &str) -> Vec<(i16, &UnitRow)> {
        let Some(&index) = self.by_code.get(&level).and_then(|codes| codes.get(code)) else {
            return Vec::new();
        };
        self.ancestors[index]
            .iter()
            .map(|&(row_level, row_index)| (row_level, &self.rows[row_index].unit))
            .collect()
    }

    /// JSON đã cache theo khóa phản hồi. Trả `(CatalogJson, true)` khi chạm
    /// cache; `(CatalogJson, false)` khi phải gọi `load`. Chỉ MISS mới encode;
    /// lỗi (kể từ `load` lẫn encode) không được cache.
    ///
    /// Giới hạn: 128 entry và tổng 16 MiB mỗi snapshot; khi sắp vượt thì dọn
    /// sạch rồi chèn lại (eviction đơn giản, không LRU). Payload quá 16 MiB
    /// vẫn trả client nhưng không cache. `std::Mutex` vì chỉ làm việc CPU đồng
    /// bộ, không chờ qua await point.
    pub(in crate::modules) fn json<T>(
        &self,
        key: ResponseKey,
        load: impl FnOnce() -> Result<T, ApiError>,
    ) -> Result<(CatalogJson, bool), ApiError>
    where
        T: Serialize,
    {
        {
            let cache = self
                .json_cache
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if let Some(entry) = cache.entries.iter().find(|entry| entry.key == key) {
                return Ok((entry.body.clone(), true));
            }
        }

        // MISS: gọi load rồi mới encode; không giữ lock trong lúc này.
        let value = load()?;
        let body = CatalogJson::encode(value)?;

        // Payload quá limit: trả client nhưng không cache.
        if body.len() > MAX_TOTAL_BYTES {
            return Ok((body, false));
        }

        let mut cache = self
            .json_cache
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        // Sắp vượt giới hạn thì clear toàn bộ rồi chèn lại.
        if cache.entries.len() >= MAX_ENTRIES || cache.total_bytes + body.len() > MAX_TOTAL_BYTES {
            cache.entries.clear();
            cache.total_bytes = 0;
        }
        // Chèn thay thế entry trùng khóa (tránh trùng khi hai thread cùng MISS).
        if let Some(position) = cache.entries.iter().position(|entry| entry.key == key) {
            cache.total_bytes -= cache.entries.remove(position).body.len();
        }
        cache.total_bytes += body.len();
        cache.entries.push(JsonEntry {
            key,
            body: body.clone(),
        });
        Ok((body, false))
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

// ---------------------------------------------------------------------------
// Entry cache: hai locale + thời điểm kiểm tra
// ---------------------------------------------------------------------------

struct Entry {
    generation: Option<i64>,
    checked_at: Instant,
    loaded_at: Instant,
    snapshots: Option<[Arc<CatalogSnapshot>; 2]>,
}

impl Entry {
    fn empty() -> Self {
        Self {
            generation: None,
            checked_at: Instant::now(),
            loaded_at: Instant::now(),
            snapshots: None,
        }
    }

    /// Snapshot cho một locale; `None` khi chưa từng nạp thành công.
    fn snapshot(&self, locale: Locale) -> Option<&Arc<CatalogSnapshot>> {
        self.snapshots.as_ref().map(|pair| &pair[locale as usize])
    }

    /// Còn dùng được trong cửa sổ refresh interval hay không.
    fn fresh(&self, now: Instant, refresh_interval: Duration) -> bool {
        self.snapshots.is_some() && now.duration_since(self.checked_at) < refresh_interval
    }

    /// TTL tính từ lần nạp, không từ lần generation check gần nhất.
    fn expired(&self, now: Instant, ttl: Duration) -> bool {
        now.duration_since(self.loaded_at) >= ttl
    }

    /// Thay thế atomically cả hai locale cùng một generation.
    fn swap(
        &mut self,
        generation: Option<i64>,
        vn: Arc<CatalogSnapshot>,
        en: Arc<CatalogSnapshot>,
        now: Instant,
    ) {
        self.generation = generation;
        self.snapshots = Some([vn, en]);
        self.checked_at = now;
        self.loaded_at = now;
    }

    /// Chỉ làm mới thời điểm kiểm tra khi generation không đổi (nhánh nhanh).
    fn touch(&mut self) {
        self.checked_at = Instant::now();
    }
}

// ---------------------------------------------------------------------------
// Kho lưu trữ snapshot
// ---------------------------------------------------------------------------

/// Bộ nhớ cache snapshot trong RAM: mỗi dataset giữ hai locale, một mutex
/// singleflight per-dataset, và kiểm tra generation qua closure do cha cấp.
pub(crate) struct SnapshotStore {
    ttl: Duration,
    refresh_interval: Duration,
    entries: [Mutex<Entry>; 2],
    // Mutex tokio per-dataset để chỉ một request nạp lại tại một thời điểm;
    // các request khác chờ an toàn giữa các await point.
    locks: [tokio::sync::Mutex<()>; 2],
}

impl SnapshotStore {
    pub(crate) fn new(ttl: Duration, refresh_interval: Duration) -> Self {
        Self {
            ttl,
            refresh_interval,
            entries: [Mutex::new(Entry::empty()), Mutex::new(Entry::empty())],
            locks: [tokio::sync::Mutex::new(()), tokio::sync::Mutex::new(())],
        }
    }

    /// Lấy snapshot của dataset; `load(locale)` trả về các dòng thô của SQL.
    ///
    /// - TTL bằng 0: trả `Ok(None)` mà không gọi closure nào (cache tắt hẳn).
    /// - Còn trong refresh interval: trả `Arc` hiện có, không chạm DB.
    /// - Hết hạn: singleflight theo dataset, kiểm tra lại sau khi giữ lock,
    ///   hỏi generation một lần; nếu không đổi thì chỉ làm mới thời điểm kiểm
    ///   tra, nếu đổi (hoặc chưa từng nạp, hoặc hết TTL) thì nạp CẢ HAI locale
    ///   bằng `try_join!` rồi thay thế atomically.
    /// - Lỗi DB/generation/load: trả lỗi qua `ApiError::from`, KHÔNG phục vụ
    ///   snapshot cũ (tránh trả dữ liệu lạc hậu khi DB lỗi).
    pub(in crate::modules) async fn get<G, GF, L, LF>(
        &self,
        dataset: Dataset,
        locale: Locale,
        generation: G,
        load: L,
    ) -> Result<Option<Arc<CatalogSnapshot>>, ApiError>
    where
        G: FnOnce() -> GF,
        GF: Future<Output = Result<Option<i64>, sqlx::Error>>,
        L: Fn(Locale) -> LF,
        LF: Future<Output = Result<Vec<SnapshotRow>, sqlx::Error>>,
    {
        if self.ttl.is_zero() {
            // TTL = 0: cache tắt, không chạm DB, không gọi closure nào.
            return Ok(None);
        }

        let index = dataset.as_index();
        let now = Instant::now();

        // Nhánh nhanh: đọc qua std Mutex đồng bộ, không giữ lock qua await.
        {
            let entry = self.entries[index]
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if entry.fresh(now, self.refresh_interval)
                && let Some(snapshot) = entry.snapshot(locale)
            {
                return Ok(Some(snapshot.clone()));
            }
        }

        // Hết hạn: vào singleflight per-dataset để chỉ một request nạp lại.
        let _guard = self.locks[index].lock().await;
        let now = Instant::now();

        // Kiểm tra lại sau khi giữ lock: request khác có thể đã nạp xong.
        {
            let entry = self.entries[index]
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if entry.fresh(now, self.refresh_interval)
                && let Some(snapshot) = entry.snapshot(locale)
            {
                return Ok(Some(snapshot.clone()));
            }
        }

        // Hỏi generation một lần cho lần làm mới này.
        let current = generation().await.map_err(ApiError::from)?;

        let need_reload = {
            let mut entry = self.entries[index]
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let unchanged = entry.generation == current
                && entry.snapshots.is_some()
                && !entry.expired(now, self.ttl);
            if unchanged {
                entry.touch();
            }
            !unchanged
        };

        if need_reload {
            // Nạp CẢ HAI locale song song; lỗi một bên làm hỏng cả lần nạp để
            // không bao giờ phục vụ hai locale lệch generation.
            let (vn_rows, en_rows) =
                tokio::try_join!(load(Locale::Vn), load(Locale::En)).map_err(ApiError::from)?;
            let vn = Arc::new(CatalogSnapshot::new(vn_rows));
            let en = Arc::new(CatalogSnapshot::new(en_rows));
            let mut entry = self.entries[index]
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            entry.swap(current, vn, en, Instant::now());
            Ok(entry.snapshot(locale).cloned())
        } else {
            let entry = self.entries[index]
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            Ok(entry.snapshot(locale).cloned())
        }
    }
}

// ---------------------------------------------------------------------------
// Cache JSON (giới hạn theo từng snapshot)
// ---------------------------------------------------------------------------

const MAX_ENTRIES: usize = 128;
const MAX_TOTAL_BYTES: usize = 16 * 1024 * 1024;

struct JsonEntry {
    key: ResponseKey,
    body: CatalogJson,
}

struct JsonCache {
    entries: Vec<JsonEntry>,
    total_bytes: usize,
}

impl JsonCache {
    fn new() -> Self {
        Self {
            entries: Vec::new(),
            total_bytes: 0,
        }
    }
}

// ---------------------------------------------------------------------------
// Kiểm thử không cần DB
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    /// Fold tên như PostgreSQL sau khi bỏ dấu tiếng Việt: chỉ còn ASCII
    /// thường để phép so sánh byte khớp `COLLATE "C"`. Dùng cùng kiểu bảng
    /// ký tự `UPPER_VI`/`LOWER_VI` như `repository.rs`.
    fn fold(name: &str) -> String {
        const UPPER_VI: &str =
            "ÀÁẢÃẠĂẰẮẲẴẶÂẦẤẨẪẬĐÈÉẺẼẸÊỀẾỂỄỆÌÍỈĨỊÒÓỎÕỌÔỒỐỔỖỘƠỜỚỞỠỢÙÚỦŨỤƯỪỨỬỮỰỲÝỶỸỴ";
        const LOWER_VI: &str =
            "àáảãạăằắẳẵặâầấẩẫậđèéẻẽẹêềếểễệìíỉĩịòóỏõọôồốổỗộơờớởỡợùúủũụưừứửữựỳýỷỹỵ";
        let upper: Vec<char> = UPPER_VI.chars().collect();
        let lower: Vec<char> = LOWER_VI.chars().collect();
        name.chars()
            .map(|c| {
                lower
                    .iter()
                    .position(|&l| l == c)
                    .map_or(c, |index| upper[index])
            })
            .flat_map(char::to_lowercase)
            .collect()
    }

    fn row(
        level: i16,
        parent_code: Option<&str>,
        type_key: &str,
        code: &str,
        name: &str,
        slug: &str,
    ) -> SnapshotRow {
        SnapshotRow {
            level,
            parent_code: parent_code.map(str::to_owned),
            type_key: type_key.to_owned(),
            folded_name: fold(name),
            unit: UnitRow {
                code: code.to_owned(),
                name: name.to_owned(),
                full_name: name.to_owned(),
                type_label: type_key.to_owned(),
                slug: slug.to_owned(),
            },
        }
    }

    /// Cây mẫu (dạng lịch sử): tỉnh 01, huyện 001/002, ward 00001/00002 thuộc
    /// huyện 001, ward 00003 thuộc huyện 002.
    fn sample_rows() -> Vec<SnapshotRow> {
        vec![
            row(1, None, "province", "01", "Hà Nội", "ha-noi"),
            row(2, Some("01"), "district", "001", "Quận A", "quan-a"),
            row(2, Some("01"), "district", "002", "Huyện B", "huyen-b"),
            row(3, Some("001"), "ward", "00001", "Phường 1", "phuong-1"),
            row(3, Some("001"), "ward", "00002", "Phường 2", "phuong-2"),
            row(3, Some("002"), "ward", "00003", "Xã C", "xa-c"),
        ]
    }

    fn sample_snapshot() -> CatalogSnapshot {
        CatalogSnapshot::new(sample_rows())
    }

    fn list_filter(
        level: i16,
        parent_code: Option<&'static str>,
        type_key: Option<&'static str>,
        slug: Option<&'static str>,
        sort: Sort,
    ) -> Filter<'static> {
        Filter {
            level,
            locale: Locale::Vn,
            parent_code,
            type_key,
            slug,
            sort,
        }
    }

    fn codes<'a>(units: &[&'a UnitRow]) -> Vec<&'a str> {
        units.iter().map(|unit| unit.code.as_str()).collect()
    }

    #[test]
    fn list_filters_by_level_parent_type_and_slug() {
        let snapshot = sample_snapshot();

        // Lọc cấp tỉnh luôn hoạt động.
        let provinces = snapshot.list(&list_filter(1, None, None, None, Sort::Code));
        assert_eq!(codes(&provinces), vec!["01"]);

        // Ward lịch sử cấp 3 lọc theo mã huyện trực tiếp.
        let wards_of_001 = snapshot.list(&list_filter(3, Some("001"), None, None, Sort::Code));
        assert_eq!(codes(&wards_of_001), vec!["00001", "00002"]);

        // Ngoại lệ: ward lịch sử nhận mã tỉnh 2 chữ số; huyện 001 và 002 đều
        // trỏ về tỉnh 01 nên cả ward của hai huyện được trả về.
        let wards_of_province = snapshot.list(&list_filter(3, Some("01"), None, None, Sort::Code));
        assert_eq!(codes(&wards_of_province), vec!["00001", "00002", "00003"]);

        // type_key là điều kiện AND với cấp.
        let districts = snapshot.list(&list_filter(
            2,
            Some("01"),
            Some("district"),
            None,
            Sort::Code,
        ));
        assert_eq!(codes(&districts), vec!["001", "002"]);

        // slug là điều kiện AND với type_key.
        let by_slug = snapshot.list(&list_filter(
            3,
            None,
            Some("ward"),
            Some("xa-c"),
            Sort::Code,
        ));
        assert_eq!(codes(&by_slug), vec!["00003"]);

        // type_key sai loại thì rỗng.
        let wrong_type = snapshot.list(&list_filter(3, None, Some("district"), None, Sort::Code));
        assert!(wrong_type.is_empty());
    }

    #[test]
    fn list_sorts_by_code_and_by_folded_name_with_code_tiebreak() {
        let snapshot = sample_snapshot();

        let by_code = snapshot.list(&list_filter(2, None, None, None, Sort::Code));
        assert_eq!(codes(&by_code), vec!["001", "002"]);

        // "huyen b" (002) trước "quan a" (001) sau khi fold.
        let by_name = snapshot.list(&list_filter(2, None, None, None, Sort::Name));
        assert_eq!(codes(&by_name), vec!["002", "001"]);

        // Hai đơn vị cùng folded_name: mã là tiêu chí phụ tăng dần.
        let mut rows = sample_rows();
        rows[1].folded_name = "aaa".into();
        rows[2].folded_name = "aaa".into();
        rows[1].unit.code = "009".into();
        let snapshot = CatalogSnapshot::new(rows);
        let by_name = snapshot.list(&list_filter(2, None, None, None, Sort::Name));
        assert_eq!(codes(&by_name), vec!["002", "009"]);
    }

    #[test]
    fn name_sort_is_byte_wise_like_collate_c() {
        // Rust String Ord và COLLATE "C" đều so theo byte UTF-8, không bỏ dấu:
        // "hoàn kiếm" (o = 0x6f) đứng trước "hà" (à = 0xc3...), còn chuỗi
        // tiền tố "hà" đứng trước "hà nội".
        let rows = vec![
            row(1, None, "province", "01", "Hà Nội", "ha-noi"),
            row(1, None, "province", "02", "Hà", "ha"),
            row(1, None, "province", "03", "Hoàn Kiếm", "hoan-kiem"),
        ];
        let snapshot = CatalogSnapshot::new(rows);
        let by_name = snapshot.list(&list_filter(1, None, None, None, Sort::Name));
        assert_eq!(codes(&by_name), vec!["03", "02", "01"]);
    }

    #[test]
    fn detail_code_returns_single_unit_and_detail_slug_orders_by_code() {
        let snapshot = sample_snapshot();

        let unit = snapshot.detail_code(2, "001").expect("mã 001 phải tồn tại");
        assert_eq!(unit.name, "Quận A");
        assert!(snapshot.detail_code(2, "999").is_none());

        // Nhiều đơn vị cùng slug: trả về sắp xếp theo mã tăng dần.
        let mut rows = sample_rows();
        rows.push(row(
            3,
            Some("002"),
            "ward",
            "00004",
            "Phường khác",
            "phuong-1",
        ));
        let snapshot = CatalogSnapshot::new(rows);
        let units = snapshot.detail_slug(3, "phuong-1");
        assert_eq!(codes(&units), vec!["00001", "00004"]);

        assert!(snapshot.detail_slug(3, "khong-co").is_empty());
    }

    #[test]
    fn path_returns_child_to_parent_order() {
        let snapshot = sample_snapshot();

        // Ward 00002: đường đi ward → huyện → tỉnh (con→cha, như ORDER BY depth).
        let path = snapshot.path(3, "00002");
        let levels: Vec<i16> = path.iter().map(|(level, _)| *level).collect();
        let path_codes: Vec<&str> = path.iter().map(|(_, unit)| unit.code.as_str()).collect();
        assert_eq!(levels, vec![3, 2, 1]);
        assert_eq!(path_codes, vec!["00002", "001", "01"]);

        // Dạng hiện tại (cấp 2 là ward): ward → tỉnh.
        let rows = vec![
            row(1, None, "province", "01", "Hà Nội", "ha-noi"),
            row(2, Some("01"), "ward", "00008", "Phường 8", "phuong-8"),
        ];
        let current = CatalogSnapshot::new(rows);
        let path = current.path(2, "00008");
        let path_codes: Vec<&str> = path.iter().map(|(_, unit)| unit.code.as_str()).collect();
        assert_eq!(path_codes, vec!["00008", "01"]);

        // Mã không tồn tại: rỗng.
        assert!(snapshot.path(3, "99999").is_empty());
    }

    #[test]
    fn snapshot_is_empty_and_tree_helpers() {
        let snapshot = sample_snapshot();
        assert!(!snapshot.is_empty());
        assert_eq!(snapshot.tree_rows().len(), 6);

        let empty = CatalogSnapshot::new(Vec::new());
        assert!(empty.is_empty());
        assert!(
            empty
                .list(&list_filter(1, None, None, None, Sort::Code))
                .is_empty()
        );
        assert!(empty.detail_code(1, "01").is_none());
        assert!(empty.path(1, "01").is_empty());
    }

    // -----------------------------------------------------------------------
    // SnapshotStore
    // -----------------------------------------------------------------------

    fn sample_load(
        loads: &AtomicUsize,
    ) -> impl Fn(Locale) -> std::future::Ready<Result<Vec<SnapshotRow>, sqlx::Error>> {
        move |_: Locale| {
            loads.fetch_add(1, Ordering::SeqCst);
            std::future::ready(Ok(sample_rows()))
        }
    }

    #[tokio::test(start_paused = true)]
    async fn ttl_zero_bypasses_everything() {
        let store = SnapshotStore::new(Duration::ZERO, Duration::from_secs(60));
        let result = store
            .get(
                Dataset::Current,
                Locale::Vn,
                || async { panic!("TTL=0 không được gọi generation") },
                |_| async { panic!("TTL=0 không được gọi load") },
            )
            .await
            .unwrap();
        assert!(result.is_none());
    }

    #[tokio::test(start_paused = true)]
    async fn refresh_interval_serves_without_database() {
        let store = SnapshotStore::new(Duration::from_secs(3600), Duration::from_secs(60));
        let loads = AtomicUsize::new(0);
        let load = sample_load(&loads);

        let first = store
            .get(
                Dataset::Current,
                Locale::Vn,
                || std::future::ready(Ok(Some(1i64))),
                &load,
            )
            .await
            .unwrap()
            .expect("lần đầu phải có snapshot");

        // Trong cửa sổ refresh: không chạm DB, trả nguyên Arc cũ.
        let second = store
            .get(
                Dataset::Current,
                Locale::Vn,
                || async { panic!("refresh interval không được hỏi generation") },
                |_| async { panic!("refresh interval không được nạp lại") },
            )
            .await
            .unwrap()
            .expect("phải có snapshot");
        assert!(Arc::ptr_eq(&first, &second));
        // Cả hai locale được nạp một lần cho lần làm mới duy nhất đó.
        assert_eq!(loads.load(Ordering::SeqCst), 2);

        // Locale còn lại cũng dùng chung lần nạp đó.
        let en = store
            .get(
                Dataset::Current,
                Locale::En,
                || std::future::ready(Ok(Some(1i64))),
                &load,
            )
            .await
            .unwrap()
            .expect("locale en phải có snapshot");
        assert!(!Arc::ptr_eq(&first, &en));
        assert_eq!(loads.load(Ordering::SeqCst), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn generation_change_reloads_both_locales_atomically() {
        let store = SnapshotStore::new(Duration::from_secs(3600), Duration::ZERO);
        let loads = AtomicUsize::new(0);
        let load = sample_load(&loads);

        let first = store
            .get(
                Dataset::Historical,
                Locale::Vn,
                || std::future::ready(Ok(Some(1i64))),
                &load,
            )
            .await
            .unwrap()
            .unwrap();

        // Generation đổi: nạp lại cả hai locale (cùng locale để so Arc ở dưới).
        let second = store
            .get(
                Dataset::Historical,
                Locale::Vn,
                || std::future::ready(Ok(Some(2i64))),
                &load,
            )
            .await
            .unwrap()
            .unwrap();
        assert!(!Arc::ptr_eq(&first, &second));
        assert_eq!(loads.load(Ordering::SeqCst), 4);

        // Không đổi generation (vẫn 2), không hết TTL: không nạp lại, trả nguyên Arc.
        let third = store
            .get(
                Dataset::Historical,
                Locale::Vn,
                || std::future::ready(Ok(Some(2i64))),
                |_| async { panic!("generation không đổi thì không nạp lại") },
            )
            .await
            .unwrap()
            .unwrap();
        assert!(Arc::ptr_eq(&second, &third));
        assert_eq!(loads.load(Ordering::SeqCst), 4);
    }

    #[tokio::test(start_paused = true)]
    async fn ttl_expiry_reloads_even_when_generation_is_unchanged() {
        let store = SnapshotStore::new(Duration::from_secs(10), Duration::ZERO);
        let loads = AtomicUsize::new(0);
        let load = sample_load(&loads);

        store
            .get(
                Dataset::Current,
                Locale::Vn,
                || std::future::ready(Ok(Some(1i64))),
                &load,
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 2);

        // Hết TTL: nạp lại dù generation không đổi.
        tokio::time::advance(Duration::from_secs(10)).await;
        store
            .get(
                Dataset::Current,
                Locale::Vn,
                || std::future::ready(Ok(Some(1i64))),
                &load,
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 4);
    }

    #[tokio::test(start_paused = true)]
    async fn refresh_expiry_reuses_snapshot_when_generation_unchanged() {
        let store = SnapshotStore::new(Duration::from_secs(3600), Duration::from_secs(10));
        let loads = AtomicUsize::new(0);
        let load = sample_load(&loads);
        let generations = AtomicUsize::new(0);

        store
            .get(
                Dataset::Current,
                Locale::Vn,
                || std::future::ready(Ok(Some(1i64))),
                &load,
            )
            .await
            .unwrap()
            .unwrap();

        // Hết refresh interval: hỏi generation một lần; không đổi thì chỉ
        // làm mới thời điểm kiểm tra, không nạp lại.
        tokio::time::advance(Duration::from_secs(10)).await;
        store
            .get(
                Dataset::Current,
                Locale::Vn,
                || {
                    generations.fetch_add(1, Ordering::SeqCst);
                    std::future::ready(Ok(Some(1i64)))
                },
                |_| async { panic!("generation không đổi thì không nạp lại") },
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(generations.load(Ordering::SeqCst), 1);
        assert_eq!(loads.load(Ordering::SeqCst), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn concurrent_requests_singleflight_the_reload() {
        let store = SnapshotStore::new(Duration::from_secs(3600), Duration::ZERO);
        let loads = AtomicUsize::new(0);
        let load = sample_load(&loads);

        let generation = || std::future::ready(Ok(Some(1i64)));
        let first = store
            .get(Dataset::Current, Locale::Vn, &generation, &load)
            .await
            .unwrap()
            .unwrap();

        // Nhiều request đồng thời cùng dataset: chỉ một lần nạp.
        let results = tokio::join!(
            store.get(Dataset::Current, Locale::Vn, &generation, &load),
            store.get(Dataset::Current, Locale::En, &generation, &load),
        );
        let second = results.0.as_ref().unwrap().as_ref().unwrap();
        // Yêu cầu En cũng dùng chung lần nạp đó: trả snapshot và không gây reload.
        assert!(results.1.as_ref().unwrap().is_some());
        // Vn trả lại nguyên Arc cũ (chứng minh singleflight, không nạp trùng).
        assert!(Arc::ptr_eq(&first, second));
        assert_eq!(loads.load(Ordering::SeqCst), 2);
    }

    #[tokio::test(start_paused = true)]
    async fn load_error_never_serves_stale_snapshot() {
        let store = SnapshotStore::new(Duration::from_secs(3600), Duration::from_secs(60));

        let first = store
            .get(
                Dataset::Current,
                Locale::Vn,
                || std::future::ready(Ok(Some(1i64))),
                |_| std::future::ready(Ok(sample_rows())),
            )
            .await
            .unwrap()
            .unwrap();
        assert!(!first.is_empty());

        // Hết TTL, generation đổi và load lỗi: phải trả lỗi, không trả cache cũ.
        tokio::time::advance(Duration::from_secs(60)).await;
        let error = store
            .get(
                Dataset::Current,
                Locale::Vn,
                || std::future::ready(Ok(Some(2i64))),
                |_| std::future::ready(Err(sqlx::Error::PoolClosed)),
            )
            .await;
        assert!(
            error.is_err(),
            "lỗi nạp phải propagates, không phục vụ cache cũ"
        );

        // Lỗi generation cũng propagates.
        let error = store
            .get(
                Dataset::Current,
                Locale::Vn,
                || std::future::ready(Err(sqlx::Error::PoolClosed)),
                |_| std::future::ready(Ok(sample_rows())),
            )
            .await;
        assert!(error.is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn datasets_are_independent_entries() {
        let store = SnapshotStore::new(Duration::from_secs(3600), Duration::ZERO);
        let loads = AtomicUsize::new(0);
        let load = sample_load(&loads);
        let generation = || std::future::ready(Ok(Some(1i64)));

        store
            .get(Dataset::Historical, Locale::Vn, &generation, &load)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 2);

        // Dataset khác là entry riêng: phải nạp lại lần nữa.
        store
            .get(Dataset::Current, Locale::Vn, &generation, &load)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(loads.load(Ordering::SeqCst), 4);
    }

    // -----------------------------------------------------------------------
    // Cache JSON
    // -----------------------------------------------------------------------

    #[test]
    fn json_cache_returns_hits_and_separates_keys() {
        let snapshot = sample_snapshot();
        let key = ResponseKey::Tree { get: false };

        // MISS đầu tiên.
        let (body, hit) = snapshot
            .json(key.clone(), || Ok(["a"]))
            .expect("encode phải thành công");
        assert!(!hit);
        assert_eq!(body.len(), 5); // ["a"]

        // Chạm cache lần hai: không gọi load.
        let (body, hit) = snapshot
            .json(key.clone(), || -> Result<(), ApiError> {
                panic!("cache hit không được gọi load")
            })
            .expect("phải trả cache");
        assert!(hit);
        assert_eq!(body.len(), 5);

        // Khóa khác (get=true) là MISS riêng.
        let (body, hit) = snapshot
            .json(ResponseKey::Tree { get: true }, || Ok(["bb"]))
            .expect("khóa khác phải MISS");
        assert!(!hit);
        assert_ne!(body.len(), 5);

        // Lỗi khi load không được cache: lần sau vẫn gọi load.
        let detail = ResponseKey::Detail {
            level: 1,
            value: "01".into(),
        };
        assert!(
            snapshot
                .json(detail.clone(), || Err::<(), _>(ApiError::not_found()))
                .is_err()
        );
        let (_, hit) = snapshot
            .json(detail, || Ok(["c"]))
            .expect("load lại sau lỗi");
        assert!(!hit);
    }

    #[test]
    fn json_cache_key_separation_for_list_variants() {
        let snapshot = sample_snapshot();
        let base = ResponseKey::List {
            get: false,
            level: 3,
            parent_code: Some("01".into()),
            type_key: None,
            slug: None,
            sort: Sort::Code,
        };
        let (first, _) = snapshot.json(base.clone(), || Ok(["x"])).unwrap();

        // Đổi slug => khóa khác => MISS, payload khác độ dài.
        let changed = ResponseKey::List {
            get: false,
            level: 3,
            parent_code: Some("01".into()),
            type_key: None,
            slug: Some("xa-c".into()),
            sort: Sort::Code,
        };
        let (second, hit) = snapshot.json(changed, || Ok(["yyy"])).unwrap();
        assert!(!hit);
        assert_ne!(first.len(), second.len());
    }

    #[test]
    fn json_cache_evicts_when_entry_limit_is_reached() {
        let snapshot = sample_snapshot();
        let keys: Vec<ResponseKey> = (0..MAX_ENTRIES)
            .map(|index| ResponseKey::Path {
                level: 1,
                code: format!("{index:02}"),
            })
            .collect();

        for key in &keys {
            snapshot.json(key.clone(), || Ok([1u8; 8])).unwrap();
        }
        // Đã đủ 128 entry; entry thứ 129 phải trigger clear-then-insert.
        let overflow = ResponseKey::Path {
            level: 1,
            code: "ff".into(),
        };
        let (_, hit) = snapshot.json(overflow, || Ok([2u8; 8])).unwrap();
        assert!(!hit);

        // Sau eviction, entry đầu tiên không còn trong cache.
        let (_, hit) = snapshot.json(keys[0].clone(), || Ok([3u8; 8])).unwrap();
        assert!(!hit);
    }

    #[test]
    fn json_cache_serves_but_never_caches_oversized_payload() {
        let snapshot = sample_snapshot();
        // Payload string 16 MiB: encode ra 16 MiB + 2 byte nháy => quá limit.
        let oversized = "x".repeat(MAX_TOTAL_BYTES);

        let (body, hit) = snapshot
            .json(ResponseKey::Tree { get: false }, || Ok(oversized.clone()))
            .unwrap();
        assert!(!hit);
        assert_eq!(body.len(), MAX_TOTAL_BYTES + 2);

        // Lần sau vẫn là MISS và payload vẫn được trả.
        let (body, hit) = snapshot
            .json(ResponseKey::Tree { get: false }, || Ok(oversized.clone()))
            .unwrap();
        assert!(!hit);
        assert_eq!(body.len(), MAX_TOTAL_BYTES + 2);
    }

    #[test]
    fn json_cache_evicts_when_total_bytes_overflow() {
        let snapshot = sample_snapshot();
        // Mỗi payload encode ra ~8 MiB (< limit một mình); hai payload cộng
        // lại vượt 16 MiB nên entry thứ hai trigger clear-then-insert.
        let payload = "y".repeat(MAX_TOTAL_BYTES / 2 + 100);
        let first = ResponseKey::Path {
            level: 1,
            code: "01".into(),
        };
        snapshot
            .json(first.clone(), || Ok(payload.clone()))
            .unwrap();

        let second = ResponseKey::Path {
            level: 1,
            code: "02".into(),
        };
        snapshot.json(second, || Ok(payload.clone())).unwrap();

        // Entry đầu tiên đã bị eviction vì tổng byte vượt limit.
        let (_, hit) = snapshot.json(first, || Ok("z".to_owned())).unwrap();
        assert!(!hit);
    }
}

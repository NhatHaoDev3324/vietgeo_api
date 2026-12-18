use std::{
    future::Future,
    sync::{Arc, Mutex},
    time::Duration,
};

use tokio::time::Instant;

use crate::response::ApiError;

use super::super::model::{Catalog, Locale};
use super::{CatalogSnapshot, SnapshotRow};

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
    pub(in crate::modules::catalog) async fn get<G, GF, L, LF>(
        &self,
        catalog: Catalog,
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

        let index = match catalog {
            Catalog::Historical => 0,
            Catalog::Current => 1,
        };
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

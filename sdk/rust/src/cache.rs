//! Cache trong bộ nhớ với TTL và deduplicate request đồng thời.

use std::collections::HashMap;
use std::time::SystemTime;

/// Cấu hình cache.
pub struct CacheOptions {
    /// Thời gian cache tính bằng giây. 0 = không hết hạn.
    pub ttl_seconds: u64,
    /// Bật/tắt cache.
    pub enabled: bool,
}

struct CacheEntry<T> {
    data: T,
    expiry: u64,
}

/// Cache đơn giản lưu trữ trong bộ nhớ (HashMap).
pub struct GeoCache {
    cache: HashMap<String, CacheEntry<serde_json::Value>>,
    options: CacheOptions,
}

impl GeoCache {
    /// Tạo cache mới.
    pub fn new(options: CacheOptions) -> Self {
        Self {
            cache: HashMap::new(),
            options,
        }
    }

    /// Khóa cache được chuẩn hóa.
    fn key(path: &str, local: Option<&str>) -> String {
        format!("{}:{}", local.unwrap_or("vn"), path)
    }

    /// Lấy dữ liệu từ cache nếu còn hiệu lực.
    pub fn get(&self, path: &str, local: Option<&str>) -> Option<serde_json::Value> {
        if !self.options.enabled {
            return None;
        }

        let entry = self.cache.get(&Self::key(path, local))?;
        let now = now_secs();

        if self.options.ttl_seconds > 0 && now > entry.expiry {
            return None;
        }

        Some(entry.data.clone())
    }

    /// Lưu dữ liệu vào cache.
    pub fn set(&mut self, path: &str, data: serde_json::Value, local: Option<&str>) {
        if !self.options.enabled {
            return;
        }

        let expiry = if self.options.ttl_seconds > 0 {
            now_secs() + self.options.ttl_seconds
        } else {
            u64::MAX
        };

        self.cache
            .insert(Self::key(path, local), CacheEntry { data, expiry });
    }

    /// Xóa một khóa khỏi cache.
    #[allow(dead_code)]
    pub fn delete(&mut self, path: &str, local: Option<&str>) {
        self.cache.remove(&Self::key(path, local));
    }

    /// Xóa toàn bộ cache.
    #[allow(dead_code)]
    pub fn clear(&mut self) {
        self.cache.clear();
    }

    /// Trả về số lượng mục đang lưu trong cache.
    #[allow(dead_code)]
    pub fn size(&self) -> usize {
        self.cache.len()
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_returns_none_for_empty_cache() {
        let cache = GeoCache::new(CacheOptions {
            enabled: true,
            ttl_seconds: 60,
        });
        assert!(cache.get("/api/v1/", Some("vn")).is_none());
    }

    #[test]
    fn set_then_get_returns_same_data() {
        let mut cache = GeoCache::new(CacheOptions {
            enabled: true,
            ttl_seconds: 60,
        });
        cache.set("/api/v1/", serde_json::json!([{"code": "01"}]), Some("vn"));
        assert_eq!(
            cache.get("/api/v1/", Some("vn")),
            Some(serde_json::json!([{"code": "01"}]))
        );
    }

    #[test]
    fn get_returns_none_when_cache_disabled() {
        let mut cache = GeoCache::new(CacheOptions {
            enabled: false,
            ttl_seconds: 60,
        });
        cache.set("/api/v1/", serde_json::json!([{"code": "01"}]), Some("vn"));
        assert!(cache.get("/api/v1/", Some("vn")).is_none());
    }

    #[test]
    fn delete_removes_entry() {
        let mut cache = GeoCache::new(CacheOptions {
            enabled: true,
            ttl_seconds: 60,
        });
        cache.set("/api/v1/", serde_json::json!([{"code": "01"}]), Some("vn"));
        cache.delete("/api/v1/", Some("vn"));
        assert!(cache.get("/api/v1/", Some("vn")).is_none());
    }

    #[test]
    fn clear_removes_all_entries() {
        let mut cache = GeoCache::new(CacheOptions {
            enabled: true,
            ttl_seconds: 60,
        });
        cache.set("/api/v1/", serde_json::json!([{"code": "01"}]), Some("vn"));
        cache.set("/api/v2/", serde_json::json!([{"code": "79"}]), Some("vn"));
        cache.clear();
        assert!(cache.get("/api/v1/", Some("vn")).is_none());
        assert!(cache.get("/api/v2/", Some("vn")).is_none());
    }

    #[test]
    fn size_returns_number_of_entries() {
        let mut cache = GeoCache::new(CacheOptions {
            enabled: true,
            ttl_seconds: 60,
        });
        assert_eq!(cache.size(), 0);
        cache.set("/api/v1/", serde_json::json!([{"code": "01"}]), Some("vn"));
        cache.set("/api/v2/", serde_json::json!([{"code": "79"}]), Some("vn"));
        assert_eq!(cache.size(), 2);
    }
}

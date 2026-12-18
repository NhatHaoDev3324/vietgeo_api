use std::sync::Mutex;

use serde::Serialize;

use crate::response::ApiError;

use super::super::{dto::CatalogJson, model::Sort};

pub(super) const MAX_ENTRIES: usize = 128;
pub(super) const MAX_TOTAL_BYTES: usize = 16 * 1024 * 1024;

/// Phiên bản, locale và generation thuộc snapshot sở hữu cache.
#[derive(Clone, Hash, PartialEq, Eq)]
pub(in crate::modules::catalog) enum ResponseKey {
    Tree {
        get: bool,
    },
    List {
        get: bool,
        level: i16,
        parent_code: Option<String>,
        type_key: Option<String>,
        slug: Option<String>,
        sort: Sort,
    },
    Detail {
        level: i16,
        value: String,
    },
    Path {
        level: i16,
        code: String,
    },
}

#[derive(Default)]
pub(super) struct ResponseCache {
    state: Mutex<CacheState>,
}

#[derive(Default)]
struct CacheState {
    entries: Vec<(ResponseKey, CatalogJson)>,
    total_bytes: usize,
}

impl ResponseCache {
    /// Trả cờ hit cùng JSON. Chỉ encode khi miss và không giữ khóa lúc encode.
    pub(super) fn get_or_encode<T: Serialize>(
        &self,
        key: ResponseKey,
        load: impl FnOnce() -> Result<T, ApiError>,
    ) -> Result<(CatalogJson, bool), ApiError> {
        {
            let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            if let Some((_, body)) = state.entries.iter().find(|(stored, _)| *stored == key) {
                return Ok((body.clone(), true));
            }
        }

        let body = CatalogJson::encode(load()?)?;
        if body.len() > MAX_TOTAL_BYTES {
            return Ok((body, false));
        }

        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if state.entries.len() >= MAX_ENTRIES || state.total_bytes + body.len() > MAX_TOTAL_BYTES {
            state.entries.clear();
            state.total_bytes = 0;
        }
        // Hai request có thể cùng miss nếu cả hai encode trước khi chèn.
        if let Some(position) = state.entries.iter().position(|(stored, _)| *stored == key) {
            let (_, previous) = state.entries.remove(position);
            state.total_bytes -= previous.len();
        }
        state.total_bytes += body.len();
        state.entries.push((key, body.clone()));
        Ok((body, false))
    }
}

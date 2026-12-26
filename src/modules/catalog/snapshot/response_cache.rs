use std::collections::HashMap;
use std::sync::Mutex;

use serde::Serialize;

use crate::response::ApiError;

use super::super::dto::CatalogJson;

pub(super) const MAX_ENTRIES: usize = 128;
pub(super) const MAX_TOTAL_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone, Hash, PartialEq, Eq)]
pub(in crate::modules::catalog) enum ResponseKey {
    Tree { get: bool },
    Provinces,
    Children { level: i16, value: String },
    Path { level: i16, code: String },
}

#[derive(Default)]
pub(super) struct ResponseCache {
    state: Mutex<CacheState>,
}

#[derive(Default)]
struct CacheState {
    entries: HashMap<ResponseKey, CatalogJson>,
    total_bytes: usize,
    order: Vec<ResponseKey>,
}

impl ResponseCache {
    pub(super) fn get_or_encode<T: Serialize>(
        &self,
        key: ResponseKey,
        load: impl FnOnce() -> Result<T, ApiError>,
    ) -> Result<(CatalogJson, bool), ApiError> {
        {
            let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
            if state.entries.contains_key(&key) {
                if let Some(position) = state.order.iter().position(|stored| *stored == key) {
                    state.order.remove(position);
                }
                state.order.push(key.clone());
                if let Some(body) = state.entries.get(&key) {
                    return Ok((body.clone(), true));
                }
            }
        }

        let body = CatalogJson::encode(load()?)?;
        if body.len() > MAX_TOTAL_BYTES {
            return Ok((body, false));
        }

        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(previous) = state.entries.remove(&key) {
            state.total_bytes -= previous.len();
        }
        state.order.retain(|stored| *stored != key);
        state.order.push(key.clone());
        state.total_bytes += body.len();
        state.entries.insert(key.clone(), body.clone());

        while state.order.len() > MAX_ENTRIES || state.total_bytes > MAX_TOTAL_BYTES {
            match state.order.first().cloned() {
                Some(oldest) => {
                    state.order.remove(0);
                    if let Some(entry) = state.entries.remove(&oldest) {
                        state.total_bytes -= entry.len();
                    }
                }
                None => break,
            }
        }
        Ok((body, false))
    }
}

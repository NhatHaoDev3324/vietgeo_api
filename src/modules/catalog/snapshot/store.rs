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

    fn snapshot(&self, locale: Locale) -> Option<&Arc<CatalogSnapshot>> {
        self.snapshots.as_ref().map(|pair| &pair[locale as usize])
    }

    fn fresh(&self, now: Instant, refresh_interval: Duration) -> bool {
        self.snapshots.is_some() && now.duration_since(self.checked_at) < refresh_interval
    }

    fn expired(&self, now: Instant, ttl: Duration) -> bool {
        now.duration_since(self.loaded_at) >= ttl
    }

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

    fn touch(&mut self) {
        self.checked_at = Instant::now();
    }
}

pub(crate) struct SnapshotStore {
    ttl: Duration,
    refresh_interval: Duration,
    entries: [Mutex<Entry>; 2],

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
            return Ok(None);
        }

        let index = match catalog {
            Catalog::Historical => 0,
            Catalog::Current => 1,
        };
        let now = Instant::now();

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

        let _guard = self.locks[index].lock().await;
        let now = Instant::now();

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

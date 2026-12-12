pub(super) mod repository;

use std::{
    future::Future,
    sync::{Arc, RwLock},
    time::Duration,
};

use serde::{Serialize, Serializer};
use tokio::{sync::Mutex, time::Instant};

use crate::{
    cache::{Key, Lifetime},
    response::ApiError,
};

use super::{ApiState, query::validate_version};

pub(super) struct Snapshot {
    pub id: i64,
    pub version: String,
    pub hash: String,
}

impl Snapshot {
    pub fn cache_key<T>(
        &self,
        resource: &'static str,
        params: T,
        lifetime: Lifetime,
    ) -> Key<'_, T> {
        Key {
            snapshot_id: self.id,
            snapshot_hash: &self.hash,
            snapshot_version: &self.version,
            resource,
            params,
            lifetime,
        }
    }

    pub fn attach<T>(self: Arc<Self>, data: T) -> SnapshotData<T> {
        SnapshotData {
            dataset_version: self,
            data,
        }
    }
}

#[derive(Serialize)]
pub(super) struct SnapshotData<T> {
    #[serde(serialize_with = "serialize_version")]
    dataset_version: Arc<Snapshot>,
    #[serde(flatten)]
    data: T,
}

fn serialize_version<S: Serializer>(snapshot: &Snapshot, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&snapshot.version)
}

pub(super) struct ActiveSnapshot {
    ttl: Duration,
    value: RwLock<Option<(Instant, Arc<Snapshot>)>>,
    refresh: Mutex<()>,
}

impl ActiveSnapshot {
    pub(super) fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            value: RwLock::new(None),
            refresh: Mutex::new(()),
        }
    }

    fn fresh(&self) -> Option<Arc<Snapshot>> {
        self.value
            .read()
            .expect("active snapshot lock poisoned")
            .as_ref()
            .filter(|(expires, _)| Instant::now() < *expires)
            .map(|(_, snapshot)| Arc::clone(snapshot))
    }

    async fn get(
        &self,
        load: impl Future<Output = Result<Option<Snapshot>, sqlx::Error>>,
    ) -> Result<Option<Arc<Snapshot>>, sqlx::Error> {
        if let Some(snapshot) = self.fresh() {
            return Ok(Some(snapshot));
        }
        let _refresh = self.refresh.lock().await;
        if let Some(snapshot) = self.fresh() {
            return Ok(Some(snapshot));
        }
        // Count freshness from before the DB read: a slow lookup must not
        // extend the window in which a newly published version can be hidden.
        let expires = Instant::now() + self.ttl;
        let Some(snapshot) = load.await? else {
            return Ok(None);
        };
        let snapshot = Arc::new(snapshot);
        *self.value.write().expect("active snapshot lock poisoned") =
            Some((expires, Arc::clone(&snapshot)));
        Ok(Some(snapshot))
    }
}

pub(super) async fn resolve(
    state: &ApiState,
    version: Option<&str>,
) -> Result<Arc<Snapshot>, ApiError> {
    if let Some(version) = version {
        validate_version(version, "dataset_version")?;
    }
    let load = repository::find(&state.pool, version);
    let snapshot = match (version, &state.active_snapshot) {
        (None, Some(active)) => active.get(load).await?,
        _ => load.await?.map(Arc::new),
    };
    snapshot.ok_or_else(|| {
        if version.is_some() {
            ApiError::not_found()
        } else {
            ApiError::dataset_unavailable()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn snapshot(version: &str) -> Snapshot {
        Snapshot {
            id: 1,
            version: version.into(),
            hash: String::new(),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn active_snapshot_pins_concurrent_reads_until_ttl() {
        let ttl = Duration::from_secs(1);
        let cache = ActiveSnapshot::new(ttl);
        let loads = AtomicUsize::new(0);
        let load = || async {
            loads.fetch_add(1, Ordering::Relaxed);
            tokio::task::yield_now().await;
            Ok(Some(snapshot("a")))
        };
        let (first, second) = tokio::join!(cache.get(load()), cache.get(load()));
        let first = first.unwrap().unwrap();
        assert!(Arc::ptr_eq(&first, &second.unwrap().unwrap()));
        assert_eq!(loads.load(Ordering::Relaxed), 1);

        tokio::time::advance(ttl - Duration::from_millis(1)).await;
        let cached = cache
            .get(async { Ok(Some(snapshot("b"))) })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(cached.version, "a");

        tokio::time::advance(Duration::from_millis(1)).await;
        let refreshed = cache
            .get(async { Ok(Some(snapshot("b"))) })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(refreshed.version, "b");
        assert_eq!(first.version, "a");
    }

    #[tokio::test(start_paused = true)]
    async fn active_snapshot_neither_caches_errors_nor_serves_expired_data() {
        let ttl = Duration::from_secs(1);
        let cache = ActiveSnapshot::new(ttl);
        assert!(cache.get(async { Ok(None) }).await.unwrap().is_none());
        let first = cache
            .get(async { Ok(Some(snapshot("a"))) })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(first.version, "a");

        tokio::time::advance(ttl).await;
        assert!(matches!(
            cache.get(async { Err(sqlx::Error::PoolClosed) }).await,
            Err(sqlx::Error::PoolClosed)
        ));
        let next = cache
            .get(async { Ok(Some(snapshot("b"))) })
            .await
            .unwrap()
            .unwrap();
        assert_eq!(next.version, "b");
    }
}

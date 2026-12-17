use std::{
    sync::atomic::{AtomicU64, Ordering::Relaxed},
    time::Duration,
};

use axum::{
    body::Bytes,
    http::header,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use tokio::{sync::Mutex, time::Instant};

use crate::response::ApiError;

#[derive(Clone)]
pub(in crate::modules) struct CatalogJson(Bytes);

impl CatalogJson {
    pub(in crate::modules) fn encode(body: impl Serialize) -> Result<Self, ApiError> {
        serde_json::to_vec(&body)
            .map(|bytes| Self(bytes.into()))
            .map_err(|error| {
                tracing::error!(%error, "cannot encode catalog response");
                ApiError::internal_server_error()
            })
    }

    pub(in crate::modules) fn len(&self) -> usize {
        self.0.len()
    }
}

impl IntoResponse for CatalogJson {
    fn into_response(self) -> Response {
        ([(header::CONTENT_TYPE, "application/json")], self.0).into_response()
    }
}

struct Cached {
    generation: i64,
    until: Instant,
    body: CatalogJson,
}

#[derive(Clone, Copy, Debug)]
pub(in crate::modules) enum Slot {
    HistoricalTree,
    HistoricalWard,
    CurrentTree,
    CurrentWard,
}

#[derive(Default)]
struct Counters {
    hits: AtomicU64,
    misses: AtomicU64,
}

#[derive(PartialEq, Serialize)]
struct SlotStatistics {
    slot: &'static str,
    hits: u64,
    misses: u64,
}

#[derive(PartialEq, Serialize)]
pub(crate) struct CacheStatistics {
    hits: u64,
    misses: u64,
    hit_rate_percent: Option<f64>,
    slots: [SlotStatistics; 4],
}

pub(crate) struct CatalogCache {
    ttl: Duration,
    entries: [Mutex<Option<Cached>>; Slot::CurrentWard as usize + 1],
    counters: [Counters; Slot::CurrentWard as usize + 1],
}

impl CatalogCache {
    pub(crate) fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            entries: std::array::from_fn(|_| Mutex::new(None)),
            counters: std::array::from_fn(|_| Counters::default()),
        }
    }

    pub(in crate::modules) fn observe(&self, slot: Slot, hit: bool) {
        let counters = &self.counters[slot as usize];
        if hit {
            counters.hits.fetch_add(1, Relaxed);
        } else {
            counters.misses.fetch_add(1, Relaxed);
        }
    }

    pub(crate) fn statistics(&self) -> CacheStatistics {
        let names = ["v1_tree", "v1_wards", "v2_tree", "v2_wards"];
        let slots = std::array::from_fn(|index| SlotStatistics {
            slot: names[index],
            hits: self.counters[index].hits.load(Relaxed),
            misses: self.counters[index].misses.load(Relaxed),
        });
        let hits = slots.iter().map(|slot| slot.hits).sum::<u64>();
        let misses = slots.iter().map(|slot| slot.misses).sum::<u64>();
        let lookups = hits as f64 + misses as f64;
        CacheStatistics {
            hits,
            misses,
            hit_rate_percent: (lookups != 0.0).then(|| hits as f64 / lookups * 100.0),
            slots,
        }
    }

    pub(in crate::modules) async fn get<T, F>(
        &self,
        slot: Option<Slot>,
        generation: impl FnOnce(Slot) -> F,
        load: impl Future<Output = Result<T, ApiError>>,
    ) -> Result<CatalogJson, ApiError>
    where
        T: Serialize,
        F: Future<Output = Result<Option<i64>, ApiError>>,
    {
        let Some(slot) = slot.filter(|_| !self.ttl.is_zero()) else {
            return CatalogJson::encode(load.await?);
        };
        let counters = &self.counters[slot as usize];
        let Some(generation) = generation(slot).await? else {
            counters.misses.fetch_add(1, Relaxed);
            return CatalogJson::encode(load.await?);
        };
        let mut entry = self.entries[slot as usize].lock().await;
        if let Some(cached) = entry.as_ref()
            && cached.generation == generation
            && cached.until > Instant::now()
        {
            counters.hits.fetch_add(1, Relaxed);
            tracing::trace!(?slot, "catalog cache hit");
            return Ok(cached.body.clone());
        }
        counters.misses.fetch_add(1, Relaxed);
        tracing::debug!(?slot, "catalog cache miss");
        let body = CatalogJson::encode(load.await?)?;
        if body.0.len() <= 1024 * 1024
            && entry
                .as_ref()
                .is_none_or(|cached| cached.generation <= generation)
        {
            *entry = Some(Cached {
                generation,
                until: Instant::now() + self.ttl,
                body: body.clone(),
            });
        }
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn bypasses_and_generation_errors_do_not_count_as_cache_lookups() {
        let cache = CatalogCache::new(Duration::from_secs(10));
        cache
            .get(
                None,
                |_| async { panic!("bypass must not check generation") },
                async { Ok(["uncached"]) },
            )
            .await
            .unwrap();
        let disabled = CatalogCache::new(Duration::ZERO);
        disabled
            .get(
                Some(Slot::CurrentTree),
                |_| async { panic!("disabled cache must not check generation") },
                async { Ok(["uncached"]) },
            )
            .await
            .unwrap();
        assert_eq!(disabled.statistics().misses, 0);
        assert_eq!(disabled.statistics().hit_rate_percent, None);

        assert!(
            cache
                .get(
                    Some(Slot::CurrentTree),
                    |_| async { Err(ApiError::not_ready()) },
                    async { Ok(["not used"]) }
                )
                .await
                .is_err()
        );
        assert_eq!(cache.statistics().misses, 0);
        assert!(
            cache
                .get(Some(Slot::CurrentWard), |_| async { Ok(None) }, async {
                    Err::<[&str; 1], _>(ApiError::dataset_unavailable())
                })
                .await
                .is_err()
        );
        let statistics = cache.statistics();
        assert_eq!((statistics.hits, statistics.misses), (0, 1));
        assert_eq!(statistics.slots[3].slot, "v2_wards");
        assert_eq!(statistics.slots[3].misses, 1);
    }

    #[tokio::test]
    async fn concurrent_waiters_count_as_hits_when_the_first_request_fills_the_slot() {
        let cache = CatalogCache::new(Duration::from_secs(10));
        let first = cache.get(Some(Slot::CurrentTree), |_| async { Ok(Some(1)) }, async {
            tokio::task::yield_now().await;
            Ok(["loaded"])
        });
        let second = cache.get(Some(Slot::CurrentTree), |_| async { Ok(Some(1)) }, async {
            Err::<[&str; 1], _>(ApiError::internal_server_error())
        });
        let (first, second) = tokio::join!(first, second);
        assert_eq!(first.unwrap().0, second.unwrap().0);
        let statistics = cache.statistics();
        assert_eq!((statistics.hits, statistics.misses), (1, 1));
        assert_eq!(
            (statistics.slots[2].hits, statistics.slots[2].misses),
            (1, 1)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn generation_and_expiration_refresh_the_payload_but_errors_do_not_replace_it() {
        let cache = CatalogCache::new(Duration::from_secs(10));
        let slot = Some(Slot::HistoricalTree);
        let at_generation = |id| move |_| std::future::ready(Ok(Some(id)));

        let first = cache
            .get(slot, at_generation(1), async { Ok(["old"]) })
            .await
            .unwrap();
        let second = cache
            .get(slot, at_generation(1), async {
                Err::<[&str; 1], _>(ApiError::not_found())
            })
            .await
            .unwrap();
        assert_eq!(first.0, second.0);
        let statistics = cache.statistics();
        assert_eq!((statistics.hits, statistics.misses), (1, 1));
        assert_eq!(statistics.hit_rate_percent, Some(50.0));

        let failed = cache
            .get(slot, at_generation(2), async {
                Err::<[&str; 1], _>(ApiError::dataset_unavailable())
            })
            .await;
        assert!(failed.is_err());
        let refreshed = cache
            .get(slot, at_generation(2), async { Ok(["new"]) })
            .await
            .unwrap();
        assert_eq!(refreshed.0, b"[\"new\"]".as_slice());

        tokio::time::advance(Duration::from_secs(10)).await;
        let reloaded = cache
            .get(slot, at_generation(2), async { Ok(["reloaded"]) })
            .await
            .unwrap();
        assert_eq!(reloaded.0, b"[\"reloaded\"]".as_slice());
        let statistics = cache.statistics();
        assert_eq!((statistics.hits, statistics.misses), (1, 4));
        assert_eq!(
            (statistics.slots[0].hits, statistics.slots[0].misses),
            (1, 4)
        );
        assert!(
            statistics.slots[1..]
                .iter()
                .all(|slot| slot.hits == 0 && slot.misses == 0)
        );
    }
}

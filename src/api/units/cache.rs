use std::time::Duration;

use axum::{
    body::Bytes,
    http::header,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use tokio::{sync::Mutex, time::Instant};

use crate::response::ApiError;

#[derive(Clone)]
pub(super) struct CatalogJson(Bytes);

impl CatalogJson {
    pub(super) fn encode(body: impl Serialize) -> Result<Self, ApiError> {
        serde_json::to_vec(&body)
            .map(|bytes| Self(bytes.into()))
            .map_err(|error| {
                tracing::error!(%error, "cannot encode catalog response");
                ApiError::internal_server_error()
            })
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
pub(super) enum Slot {
    HistoricalTree,
    HistoricalWard,
    CurrentTree,
    CurrentWard,
}

impl Slot {
    pub(super) fn is_historical(self) -> bool {
        matches!(self, Self::HistoricalTree | Self::HistoricalWard)
    }
}

pub(in crate::api) struct CatalogCache {
    ttl: Duration,
    entries: [Mutex<Option<Cached>>; Slot::CurrentWard as usize + 1],
}

impl CatalogCache {
    pub(in crate::api) fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            entries: std::array::from_fn(|_| Mutex::new(None)),
        }
    }

    pub(super) async fn get<T, F>(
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
        let Some(generation) = generation(slot).await? else {
            return CatalogJson::encode(load.await?);
        };
        let mut entry = self.entries[slot as usize].lock().await;
        if let Some(cached) = entry.as_ref()
            && cached.generation == generation
            && cached.until > Instant::now()
        {
            tracing::trace!(?slot, "catalog cache hit");
            return Ok(cached.body.clone());
        }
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
    }
}

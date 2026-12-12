mod redis;

use std::{future::Future, sync::Arc};

use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;

use crate::config::CacheConfig;

const STRIPES: usize = 128;
const MAX_VALUE_BYTES: usize = 256 * 1024;

#[derive(Clone)]
pub(crate) struct Cache(Option<Arc<Enabled>>);

struct Enabled {
    redis: redis::Redis,
    namespace: String,
    lifetimes: [u64; 4],
    fill: [Mutex<()>; STRIPES],
}

#[derive(Clone, Copy)]
pub(crate) enum Lifetime {
    Unit,
    List,
    Lookup,
    Metadata,
}

pub(crate) struct Key<'a, T> {
    pub snapshot_id: i64,
    pub snapshot_hash: &'a str,
    pub snapshot_version: &'a str,
    pub resource: &'static str,
    pub params: T,
    pub lifetime: Lifetime,
}

impl Cache {
    pub(crate) fn new(config: CacheConfig) -> Result<Self, &'static str> {
        let Some(url) = config.url.as_deref() else {
            return Ok(Self(None));
        };
        Ok(Self(Some(Arc::new(Enabled {
            redis: redis::Redis::new(url, config.connect_timeout, config.command_timeout)?,
            namespace: config.namespace,
            lifetimes: [
                config.unit_ttl,
                config.list_ttl,
                config.lookup_ttl,
                config.metadata_ttl,
            ],
            fill: std::array::from_fn(|_| Mutex::new(())),
        }))))
    }

    pub(crate) async fn prime(&self) {
        if let Some(cache) = &self.0 {
            cache.redis.connection().await;
        } else {
            tracing::info!("Redis cache disabled");
        }
    }

    pub(crate) async fn load<T, E, F>(
        &self,
        spec: Option<Key<'_, impl Serialize>>,
        load: F,
    ) -> Result<T, E>
    where
        T: Serialize + DeserializeOwned,
        F: Future<Output = Result<T, E>>,
    {
        let (Some(cache), Some(spec)) = (&self.0, spec) else {
            return load.await;
        };
        let Ok(params) = serde_json::to_vec(&spec.params) else {
            return load.await;
        };
        let digest = Sha256::digest(params);
        // The resource/ID are also in the key; use the full key to spread hot no-argument resources.
        let key = format!(
            "{}:v1:cache2:{}:{}:{}:{}:{digest:x}",
            cache.namespace,
            spec.snapshot_id,
            spec.snapshot_hash,
            spec.snapshot_version,
            spec.resource
        );
        let Some(data) = cache.get(&key, spec.resource).await else {
            return load.await;
        };
        if let Some(data) = data {
            return Ok(data);
        }
        let stripe = &cache.fill[usize::from(Sha256::digest(key.as_bytes())[0]) % STRIPES];
        let guard = stripe.lock().await;
        match cache.get(&key, spec.resource).await {
            Some(Some(data)) => return Ok(data),
            Some(None) => {}
            None => {
                drop(guard);
                return load.await;
            }
        }
        let data = load.await?;
        cache
            .put(
                &key,
                spec.resource,
                &data,
                cache.lifetimes[spec.lifetime as usize],
            )
            .await;
        drop(guard);
        Ok(data)
    }
}

impl Enabled {
    // Outer None = Redis unavailable. Inner None = cache miss or invalid cache entry.
    async fn get<T: DeserializeOwned>(
        &self,
        key: &str,
        resource: &'static str,
    ) -> Option<Option<T>> {
        let mut connection = self.redis.connection().await?;
        let result: ::redis::RedisResult<Option<Vec<u8>>> = ::redis::cmd("GET")
            .arg(key)
            .query_async(&mut connection.handle)
            .await;
        match result {
            Ok(Some(bytes)) => match serde_json::from_slice(&bytes) {
                Ok(data) => {
                    tracing::debug!(resource, result = "hit", "Redis lookup");
                    Some(Some(data))
                }
                Err(_) => {
                    tracing::warn!(
                        resource,
                        "Invalid Redis cache entry; refreshing from PostgreSQL"
                    );
                    Some(None)
                }
            },
            Ok(None) => {
                tracing::debug!(resource, result = "miss", "Redis lookup");
                Some(None)
            }
            Err(error) => {
                self.redis.failed(&connection, "GET", &error);
                None
            }
        }
    }

    async fn put(&self, key: &str, resource: &'static str, data: &impl Serialize, ttl: u64) {
        let Ok(bytes) = serde_json::to_vec(data) else {
            tracing::warn!(resource, "Could not serialize cache entry");
            return;
        };
        if bytes.len() > MAX_VALUE_BYTES {
            return;
        }
        let Some(mut connection) = self.redis.connection().await else {
            return;
        };
        if let Err(error) = ::redis::cmd("SET")
            .arg(key)
            .arg(bytes)
            .arg("EX")
            .arg(ttl)
            .query_async::<()>(&mut connection.handle)
            .await
        {
            self.redis.failed(&connection, "SET", &error);
        }
    }
}

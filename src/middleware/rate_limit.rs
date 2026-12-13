use std::{
    collections::{HashMap, hash_map::Entry},
    net::IpAddr,
    num::NonZeroU32,
    sync::Mutex,
    time::{Duration, Instant},
};

const TOKEN: u64 = 1_000_000_000;
const MAX_IP_BUCKETS: usize = 16_384;
const IDLE_TTL: Duration = Duration::from_secs(60);
const PRUNE_INTERVAL: Duration = Duration::from_secs(15);

pub(crate) struct RateLimiter {
    quota: Quota,
    table: Mutex<Table>,
}

impl RateLimiter {
    pub(crate) fn new(requests_per_second: NonZeroU32, burst: NonZeroU32) -> Self {
        Self {
            quota: Quota::new(requests_per_second, burst),
            table: Mutex::new(Table::new(Instant::now())),
        }
    }

    pub(crate) fn check(&self, client: Option<IpAddr>) -> Result<(), u64> {
        let started = tracing::enabled!(tracing::Level::TRACE).then(Instant::now);
        let mut table = self.table.lock().expect("rate limiter lock poisoned");
        let acquired = Instant::now();
        let result = table.check(client, self.quota, acquired);
        drop(table);
        if let Some(started) = started {
            tracing::trace!(
                lock_wait_ns = acquired.duration_since(started).as_nanos() as u64,
                "rate limiter lock acquired"
            );
        }
        result
    }
}

#[derive(Clone, Copy)]
struct Quota {
    requests_per_second: u64,
    capacity: u64,
}

impl Quota {
    fn new(requests_per_second: NonZeroU32, burst: NonZeroU32) -> Self {
        Self {
            requests_per_second: u64::from(requests_per_second.get()),
            capacity: u64::from(burst.get()) * TOKEN,
        }
    }
}

struct Bucket {
    tokens: u64,
    last_use: Instant,
}

impl Bucket {
    fn available(&self, quota: Quota, now: Instant) -> u64 {
        let earned =
            now.duration_since(self.last_use).as_nanos() * u128::from(quota.requests_per_second);
        (u128::from(self.tokens) + earned).min(u128::from(quota.capacity)) as u64
    }
}

struct Table {
    buckets: HashMap<Option<IpAddr>, Bucket>,
    next_prune: Instant,
}

impl Table {
    fn new(now: Instant) -> Self {
        Self {
            buckets: HashMap::new(),
            next_prune: now + PRUNE_INTERVAL,
        }
    }

    fn check(&mut self, client: Option<IpAddr>, quota: Quota, now: Instant) -> Result<(), u64> {
        if now >= self.next_prune {
            self.buckets.retain(|_, bucket| {
                now.duration_since(bucket.last_use) < IDLE_TTL
                    || bucket.available(quota, now) < quota.capacity
            });
            self.next_prune = now + PRUNE_INTERVAL;
        }

        let has_room = self.buckets.len() < MAX_IP_BUCKETS;
        match self.buckets.entry(client) {
            Entry::Occupied(mut entry) => {
                let bucket = entry.get_mut();
                let available = bucket.available(quota, now);
                if available < TOKEN {
                    return Err(1);
                }
                bucket.tokens = available - TOKEN;
                bucket.last_use = now;
            }
            Entry::Vacant(entry) if has_room => {
                entry.insert(Bucket {
                    tokens: quota.capacity - TOKEN,
                    last_use: now,
                });
            }
            Entry::Vacant(_) => {
                let until_prune = self.next_prune.duration_since(now);
                return Err(until_prune.as_secs() + u64::from(until_prune.subsec_nanos() != 0));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use super::*;

    fn quota(rate: u32, burst: u32) -> Quota {
        Quota::new(
            NonZeroU32::new(rate).unwrap(),
            NonZeroU32::new(burst).unwrap(),
        )
    }

    fn ip(index: u32) -> Option<IpAddr> {
        Some(Ipv4Addr::from(index).into())
    }

    #[test]
    fn burst_is_per_ip_and_refill_preserves_partial_credit() {
        let start = Instant::now();
        let mut table = Table::new(start);
        let quota = quota(3, 2);
        assert_eq!(table.check(ip(1), quota, start), Ok(()));
        assert_eq!(table.check(ip(1), quota, start), Ok(()));
        assert_eq!(table.check(ip(1), quota, start), Err(1));
        assert_eq!(table.check(ip(2), quota, start), Ok(()));

        let check_at = |ms| start + Duration::from_millis(ms);
        assert_eq!(table.check(ip(1), quota, check_at(333)), Err(1));
        assert_eq!(table.check(ip(1), quota, check_at(334)), Ok(()));
        assert_eq!(table.check(ip(1), quota, check_at(666)), Err(1));
        assert_eq!(table.check(ip(1), quota, check_at(667)), Ok(()));
        assert_eq!(table.check(ip(1), quota, check_at(667)), Err(1));
    }

    #[test]
    fn capacity_rejects_new_addresses_without_resetting_active_quotas() {
        let start = Instant::now();
        let mut table = Table::new(start);
        let quota = quota(1, 2);
        for index in 0..MAX_IP_BUCKETS as u32 {
            assert_eq!(table.check(ip(index), quota, start), Ok(()));
        }
        assert_eq!(table.check(ip(0), quota, start), Ok(()));
        assert_eq!(
            table.check(None, quota, start),
            Err(PRUNE_INTERVAL.as_secs()),
        );
        assert_eq!(table.check(ip(0), quota, start), Err(1));
        assert_eq!(table.check(None, quota, start + IDLE_TTL), Ok(()));
    }

    #[test]
    fn idle_bucket_with_unreplenished_tokens_is_not_pruned() {
        let start = Instant::now();
        let mut table = Table::new(start);
        let quota = quota(1, 61);
        for _ in 0..61 {
            assert_eq!(table.check(ip(1), quota, start), Ok(()));
        }
        let now = start + IDLE_TTL;
        for _ in 0..60 {
            assert_eq!(table.check(ip(1), quota, now), Ok(()));
        }
        assert_eq!(table.check(ip(1), quota, now), Err(1));
    }
}

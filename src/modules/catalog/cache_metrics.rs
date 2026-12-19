use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use serde::Serialize;

#[derive(Clone, Copy)]
pub(super) enum Slot {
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

#[derive(Default)]
pub(crate) struct CacheMetrics {
    counters: [Counters; 4],
}

impl CacheMetrics {
    pub(super) fn observe(&self, slot: Slot, hit: bool) {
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
}

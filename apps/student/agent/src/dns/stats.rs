//! Counters of the DNS server.

use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Default)]
pub struct Stats {
    pub queries_total: AtomicU64,
    pub blocked_total: AtomicU64,
    pub upstream_fail_total: AtomicU64,
}

pub fn count(counter: &AtomicU64) {
    counter.fetch_add(1, Ordering::Relaxed);
}

impl Stats {
    pub fn log(&self) {
        tracing::info!(
            queries_total = self.queries_total.load(Ordering::Relaxed),
            blocked_total = self.blocked_total.load(Ordering::Relaxed),
            upstream_fail_total = self.upstream_fail_total.load(Ordering::Relaxed),
            "DNS"
        );
    }
}

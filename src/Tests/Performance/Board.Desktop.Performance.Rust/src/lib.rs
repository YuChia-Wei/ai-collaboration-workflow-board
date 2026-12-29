//! Shared workload for independent timing and allocation executables.
pub mod fixture;
pub mod workspace;

use serde_json::{Value, json};
use std::{
    fs,
    time::{Duration, Instant},
};

pub const WARMUP: i32 = 5;
pub const SAMPLES: i32 = 50;
pub const TOTAL: i32 = WARMUP + SAMPLES;
pub const TIMEOUT: Duration = Duration::from_secs(5);
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

pub fn latency(values: &[f64]) -> Value {
    assert_eq!(values.len(), SAMPLES as usize);
    assert!(values.iter().all(|v| v.is_finite() && *v >= 0.));
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = |p: usize| sorted[(p * sorted.len()).div_ceil(100) - 1];
    json!({"p50Ms":rank(50),"p95Ms":rank(95),"p99Ms":rank(99),"maxMs":rank(100),"samplesMs":values})
}

pub fn footprint() -> Value {
    if !cfg!(target_os = "linux") {
        return Value::Null;
    }
    let status = fs::read_to_string("/proc/self/status").expect("Linux process status");
    let bytes = |field| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(field))
            .and_then(|line| line.split_whitespace().next())
            .and_then(|kb| kb.parse::<u64>().ok())
            .expect("process memory")
            * 1024
    };
    json!({"workingSetBytes":bytes("VmRSS:"),"processPeakBytes":bytes("VmHWM:")})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nearest_rank_and_order_match_the_reference() {
        let values: Vec<_> = (1..=SAMPLES).rev().map(f64::from).collect();
        let report = latency(&values);
        assert_eq!(report["p50Ms"], 25.);
        assert_eq!(report["p95Ms"], 48.);
        assert_eq!(report["p99Ms"], 50.);
        assert_eq!(report["samplesMs"][0], 50.);
    }
}

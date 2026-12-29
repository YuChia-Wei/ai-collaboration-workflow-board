mod fixture;
#[cfg(feature = "window")]
mod window;
mod workspace;

use serde_json::{Value, json};
use std::{
    env, fs,
    path::Path,
    time::{Duration, Instant},
};
use uuid::Uuid;

const WARMUP: i32 = 5;
const SAMPLES: i32 = 50;
const TOTAL: i32 = WARMUP + SAMPLES;
const TIMEOUT: Duration = Duration::from_secs(5);
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn latency(values: &[f64]) -> Value {
    assert_eq!(values.len(), SAMPLES as usize);
    assert!(values.iter().all(|v| v.is_finite() && *v >= 0.));
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = |p: usize| sorted[(p * sorted.len()).div_ceil(100) - 1];
    json!({"p50Ms":rank(50),"p95Ms":rank(95),"p99Ms":rank(99),"maxMs":rank(100),"samplesMs":values})
}

fn footprint() -> Value {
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

fn main() -> Result<()> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    #[cfg(feature = "window")]
    if args.len() == 2 && (args[0] == "--window-worker" || args[0] == "--large-window-worker") {
        return window::run_child(Path::new(&args[1]), args[0] == "--large-window-worker");
    }
    let large = args.len() == 3 && args[2] == "--large-window";
    let window = large || (args.len() == 3 && args[2] == "--window");
    let size = if large {
        fixture::LARGE
    } else {
        fixture::STANDARD
    };
    if (args.len() != 2 && !window) || args[0] != "--data-root" || !Path::new(&args[1]).is_dir() {
        return Err(
            "Usage: desktop-performance --data-root <existing scratch directory> [--window|--large-window]".into(),
        );
    }
    let root = Path::new(&args[1])
        .canonicalize()?
        .join(format!("board-desktop-rust-{}", Uuid::new_v4().simple()));
    fs::create_dir(&root)?;
    let result = if window {
        #[cfg(not(feature = "window"))]
        return Err("Build desktop-performance with --features window".into());
        #[cfg(feature = "window")]
        window::launch(&root, large)?
    } else {
        workspace::run(&root)?
    };
    let mode = if large {
        "large-window"
    } else if window {
        "window"
    } else {
        "workspace"
    };
    println!(
        "{}",
        json!({
            "version":"board-desktop-v1", "mode":mode,
            "platform":env::consts::OS,"architecture":env::consts::ARCH,
            "configuration":if cfg!(debug_assertions) {"Debug"} else {"Release"},
            "dataset":{"products":size.products,"itemsPerProduct":size.cards},
            "warmup":WARMUP,"samples":SAMPLES,"result":result
        })
    );
    Ok(())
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

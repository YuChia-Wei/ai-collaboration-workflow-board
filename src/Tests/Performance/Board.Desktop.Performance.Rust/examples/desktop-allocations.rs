//! Diagnostics only. This target neither replaces the production allocator
//! nor supplies latencies to the comparison tool.
use board_performance::{Counter, Observation, SYSTEM, Stats, controls, live};
use desktop_performance::{
    Result, SAMPLES, TIMEOUT, WARMUP,
    fixture::STANDARD,
    footprint,
    workspace::{self, Elapsed, Meter},
};
use serde_json::{Value, json};
use std::{env, fs, path::Path};
use uuid::Uuid;

#[global_allocator]
static GLOBAL: Counter = SYSTEM;

struct Allocations;
impl Meter for Allocations {
    type Start = Stats;
    type Observation = Observation;

    fn begin() -> Stats {
        Observation::begin()
    }

    fn finish(before: Stats, _: f64) -> Observation {
        Observation::finish(before)
    }

    fn report(samples: &[Observation]) -> Value {
        assert_eq!(samples.len(), SAMPLES as usize);
        let bytes = samples
            .iter()
            .map(|s| s.rust.bytes_allocated)
            .collect::<Vec<_>>();
        let counts = |get: fn(&Observation) -> usize| samples.iter().map(get).collect::<Vec<_>>();
        let levels = |get: fn(&Observation) -> i64| samples.iter().map(get).collect::<Vec<_>>();
        json!({
            "bytesPerOperation": bytes.iter().sum::<usize>() as f64 / f64::from(SAMPLES),
            "samplesBytes":bytes,
            "allocations":counts(|s|s.rust.allocations),
            "reallocations":counts(|s|s.rust.reallocations),
            "deallocations":counts(|s|s.rust.deallocations),
            "freedBytes":counts(|s|s.rust.bytes_deallocated),
            "sqlitePeakBytes":levels(|s|s.sqlite_bytes.peak),
            "sqliteEndBytes":levels(|s|s.sqlite_bytes.current),
            "sqlitePeakBlocks":levels(|s|s.sqlite_blocks.peak),
            "sqliteEndBlocks":levels(|s|s.sqlite_blocks.current)
        })
    }
}

struct Checkpoint {
    live_bytes: usize,
    live_blocks: usize,
    sqlite_bytes: i64,
    sqlite_blocks: i64,
    working_set: Option<u64>,
    process_peak: Option<u64>,
    descriptors: Option<usize>,
    handles: Option<u64>,
}
impl Checkpoint {
    fn take() -> Self {
        let stats = live();
        let process = footprint();
        let descriptors = if cfg!(target_os = "linux") {
            // Exclude the directory descriptor opened for this enumeration.
            Some(
                fs::read_dir("/proc/self/fd")
                    .expect("descriptor listing")
                    .count()
                    - 1,
            )
        } else {
            None
        };
        Self {
            live_bytes: stats.bytes,
            live_blocks: stats.blocks,
            sqlite_bytes: stats.sqlite_bytes,
            sqlite_blocks: stats.sqlite_blocks,
            working_set: process["workingSetBytes"].as_u64(),
            process_peak: process["processPeakBytes"].as_u64(),
            descriptors,
            handles: process["handles"].as_u64(),
        }
    }
    fn report(self, reads: usize) -> Value {
        json!({
            "reads":reads,"liveRustBytes":self.live_bytes,"liveRustBlocks":self.live_blocks,
            "sqliteBytes":self.sqlite_bytes, "sqliteBlocks":self.sqlite_blocks,
            "workingSetBytes":self.working_set, "processPeakBytes":self.process_peak,
            "fileDescriptors":self.descriptors, "handles":self.handles,
        })
    }
}

fn main() -> Result<()> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    let [flag, path] = args.as_slice() else {
        return Err("Use --data-root <existing scratch directory>".into());
    };
    if flag != "--data-root" || !Path::new(path).is_dir() {
        return Err("Expected an existing scratch directory".into());
    }
    let root = Path::new(path)
        .canonicalize()?
        .join(format!("board-rust-memory-{}", Uuid::new_v4().simple()));
    fs::create_dir(&root)?;
    let control = controls(&root)?;
    // Give both runtimes the same first pass, but never present a latency
    // taken under instrumentation as a result for the normal desktop.
    workspace::pass::<Elapsed>(&root.join("latency"))?;
    let mut operations = workspace::pass::<Allocations>(&root.join("allocations"))?;
    let allocations = operations.as_object_mut().expect("operation report");
    allocations.shift_remove("openMs");
    allocations.shift_remove("firstReadAfterReopenMs");

    // Snapshot on the worker after previous callbacks have finished. Output
    // serialization is delayed until all eleven fixed-size samples are stored.
    let states = workspace::retention(&root.join("retention"), |worker| {
        worker
            .schedule(|_| Checkpoint::take())
            .recv_timeout(TIMEOUT)
            .expect("memory checkpoint")
    })?;
    assert_eq!(states.len(), 11);
    let retention = states
        .into_iter()
        .enumerate()
        .map(|(i, s)| s.report(i * 200))
        .collect::<Vec<_>>();
    println!(
        "{}",
        json!({
            "version":"board-desktop-v1", "mode":"allocations",
            "platform":env::consts::OS,"architecture":env::consts::ARCH,
            "configuration":if cfg!(debug_assertions) {"Debug"} else {"Release"},
            "dataset":{"products":STANDARD.products,"itemsPerProduct":STANDARD.cards},
            "warmup":WARMUP,"samples":SAMPLES,
            "result":{"controls":control, "allocations":operations, "retention":retention}
        })
    );
    Ok(())
}

//! Diagnostics only. This target neither replaces the production allocator
//! nor supplies latencies to the comparison tool.
use desktop_performance::{
    Result, SAMPLES, TIMEOUT, WARMUP,
    fixture::STANDARD,
    footprint,
    workspace::{self, Elapsed, Meter},
};
use rusqlite::ffi;
use serde_json::{Value, json};
use stats_alloc::{INSTRUMENTED_SYSTEM, Stats, StatsAlloc};
use std::{alloc::System, env, fs, hint::black_box, path::Path, time::Instant};
use uuid::Uuid;

#[global_allocator]
static GLOBAL: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

#[derive(Clone, Copy)]
struct Usage {
    current: i64,
    peak: i64,
}

fn status(code: i32, reset: bool) -> Usage {
    let mut current = 0;
    let mut peak = 0;
    // SAFETY: both status outputs are distinct writable i64s valid through
    // the call. SQLite copies counters synchronously and retains no pointers.
    let rc = unsafe { ffi::sqlite3_status64(code, &mut current, &mut peak, reset.into()) };
    assert_eq!(rc, ffi::SQLITE_OK);
    assert!(current >= 0 && peak >= current);
    Usage { current, peak }
}

struct Observation {
    rust: Stats,
    sqlite_bytes: Usage,
    sqlite_blocks: Usage,
}

struct Allocations;
impl Meter for Allocations {
    type Start = Stats;
    type Observation = Observation;

    fn begin() -> Stats {
        // Reset only high-water marks. Current use is never reset or
        // subtracted from the reported SQLite peak.
        status(ffi::SQLITE_STATUS_MEMORY_USED, true);
        status(ffi::SQLITE_STATUS_MALLOC_COUNT, true);
        GLOBAL.stats()
    }

    fn finish(before: Stats, _: f64) -> Observation {
        Observation {
            rust: GLOBAL.stats() - before,
            sqlite_bytes: status(ffi::SQLITE_STATUS_MEMORY_USED, false),
            sqlite_blocks: status(ffi::SQLITE_STATUS_MALLOC_COUNT, false),
        }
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

fn controls(root: &Path) -> Result<Value> {
    let sql = rusqlite::Connection::open(root.join("control.sqlite"))?;
    let before = Allocations::begin();
    sql.execute_batch("CREATE TABLE sample(data); INSERT INTO sample VALUES (zeroblob(65536));")?;
    let native = Allocations::finish(before, 0.);
    assert!(native.sqlite_bytes.peak > 0 && native.sqlite_blocks.peak > 0);
    drop(sql);

    const BLANK_ROUNDS: u32 = 10000;
    let mut empty_bytes = 0;
    let started = Instant::now();
    for _ in 0..BLANK_ROUNDS {
        let blank = Allocations::begin();
        let empty = black_box(Allocations::finish(blank, 0.));
        empty_bytes += empty.rust.bytes_allocated;
        assert_eq!(empty.rust, Stats::default(), "instrumented blank interval");
    }
    let blank_ns = started.elapsed().as_nanos() / u128::from(BLANK_ROUNDS);
    let before = Allocations::begin();
    let mut data = black_box(vec![0u8; 8192]);
    let made = Allocations::finish(before, 0.).rust;
    assert_eq!((made.allocations, made.bytes_allocated), (1, 8192));
    data.reserve_exact(8192);
    black_box(&data);
    let grown = Allocations::finish(before, 0.).rust;
    assert_eq!((grown.reallocations, grown.bytes_allocated), (1, 16384));
    drop(data);
    let closed = Allocations::finish(before, 0.).rust;
    assert_eq!((closed.deallocations, closed.bytes_deallocated), (1, 16384));
    Ok(json!({
        "emptyRounds":BLANK_ROUNDS, "emptyBytes":empty_bytes, "emptyIntervalNs":blank_ns,
        "allocationBytes":made.bytes_allocated, "grownBytes":grown.bytes_allocated,
        "releasedBytes":closed.bytes_deallocated, "sqlitePeakBytes":native.sqlite_bytes.peak
    }))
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
        let stats = GLOBAL.stats();
        let sqlite_bytes = status(ffi::SQLITE_STATUS_MEMORY_USED, false).current;
        let sqlite_blocks = status(ffi::SQLITE_STATUS_MALLOC_COUNT, false).current;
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
            live_bytes: stats.bytes_allocated - stats.bytes_deallocated,
            live_blocks: stats.allocations - stats.deallocations,
            sqlite_bytes,
            sqlite_blocks,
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

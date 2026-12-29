//! Test-only system allocator and SQLite counters. The host executable
//! opts in explicitly with `#[global_allocator]`. A window covers *all*
//! threads, including the host and communication with the test client.
mod process;
pub use process::{descriptors, footprint};
use rusqlite::ffi;
use serde_json::{Value, json};
pub use stats_alloc::Stats;
use stats_alloc::{INSTRUMENTED_SYSTEM, StatsAlloc};
use std::{alloc::System, hint::black_box, path::Path, time::Instant};
pub type Counter = &'static StatsAlloc<System>;
pub const SYSTEM: Counter = &INSTRUMENTED_SYSTEM;

#[derive(Clone, Copy)]
pub struct Usage {
    pub current: i64,
    pub peak: i64,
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

pub struct Observation {
    pub rust: Stats,
    pub sqlite_bytes: Usage,
    pub sqlite_blocks: Usage,
}

impl Observation {
    pub fn begin() -> Stats {
        // Reset only high-water marks. Current use is never reset or
        // subtracted from the reported SQLite peak.
        status(ffi::SQLITE_STATUS_MEMORY_USED, true);
        status(ffi::SQLITE_STATUS_MALLOC_COUNT, true);
        SYSTEM.stats()
    }

    pub fn finish(before: Stats) -> Observation {
        Observation {
            rust: SYSTEM.stats() - before,
            sqlite_bytes: status(ffi::SQLITE_STATUS_MEMORY_USED, false),
            sqlite_blocks: status(ffi::SQLITE_STATUS_MALLOC_COUNT, false),
        }
    }
}

pub struct Live {
    pub bytes: usize,
    pub blocks: usize,
    pub sqlite_bytes: i64,
    pub sqlite_blocks: i64,
}

pub fn live() -> Live {
    let stats = SYSTEM.stats();
    Live {
        bytes: stats.bytes_allocated - stats.bytes_deallocated,
        blocks: stats.allocations - stats.deallocations,
        sqlite_bytes: status(ffi::SQLITE_STATUS_MEMORY_USED, false).current,
        sqlite_blocks: status(ffi::SQLITE_STATUS_MALLOC_COUNT, false).current,
    }
}

/// Call on a single thread before creating the worker pool or opening
/// any business data. Blank windows must have no unrelated allocations.
pub fn controls(root: &Path) -> rusqlite::Result<Value> {
    let sql = rusqlite::Connection::open(root.join("control.sqlite"))?;
    let before = Observation::begin();
    sql.execute_batch("CREATE TABLE sample(data); INSERT INTO sample VALUES (zeroblob(65536));")?;
    let native = Observation::finish(before);
    assert!(native.sqlite_bytes.peak > 0 && native.sqlite_blocks.peak > 0);
    drop(sql);

    const BLANK_ROUNDS: u32 = 10000;
    let mut empty_bytes = 0;
    let started = Instant::now();
    for _ in 0..BLANK_ROUNDS {
        let blank = Observation::begin();
        let empty = black_box(Observation::finish(blank));
        empty_bytes += empty.rust.bytes_allocated;
        assert_eq!(empty.rust, Stats::default(), "instrumented blank interval");
    }
    let blank_ns = started.elapsed().as_nanos() / u128::from(BLANK_ROUNDS);
    let before = Observation::begin();
    let mut data = black_box(vec![0u8; 8192]);
    let made = Observation::finish(before).rust;
    assert_eq!((made.allocations, made.bytes_allocated), (1, 8192));
    data.reserve_exact(8192);
    black_box(&data);
    let grown = Observation::finish(before).rust;
    assert_eq!((grown.reallocations, grown.bytes_allocated), (1, 16384));
    drop(data);
    let closed = Observation::finish(before).rust;
    assert_eq!((closed.deallocations, closed.bytes_deallocated), (1, 16384));
    Ok(json!({
        "emptyRounds":BLANK_ROUNDS, "emptyBytes":empty_bytes, "emptyIntervalNs":blank_ns,
        "allocationBytes":made.bytes_allocated, "grownBytes":grown.bytes_allocated,
        "releasedBytes":closed.bytes_deallocated, "sqlitePeakBytes":native.sqlite_bytes.peak
    }))
}

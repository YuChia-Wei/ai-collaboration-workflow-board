//! Lifetime diagnostic with process-wide allocation counting only in this
//! binary. Sample after closing each window and after each run_native.
#[path = "support/lifetime.rs"]
mod lifetime;
mod support;
use board_performance::{Counter, SYSTEM, descriptors, footprint, live};

#[global_allocator]
static GLOBAL: Counter = SYSTEM;

fn checkpoint(stage: &str, number: usize) {
    let memory = live();
    let process = footprint();
    println!(
        "allocation {}",
        serde_json::json!({
            "after": stage, "number": number,
            "liveRustBytes": memory.bytes, "liveRustBlocks": memory.blocks,
            "sqliteBytes": memory.sqlite_bytes, "sqliteBlocks": memory.sqlite_blocks,
            "workingSetBytes": process["workingSetBytes"], "processPeakBytes": process["processPeakBytes"],
            "fileDescriptors": descriptors(), "handles": process["handles"],
        })
    );
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    lifetime::run(checkpoint)
}

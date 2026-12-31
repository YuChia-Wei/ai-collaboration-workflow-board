//! Separate measurement host for the production router. No probe routes,
//! flags, allocator or diagnostic dependencies are added to board-api.
use board_api::{Config, router};
use board_performance::{Counter, Observation, SYSTEM, controls, descriptors, footprint, live};
use serde_json::{Value, json};
use std::io::{self, Write};

#[global_allocator]
static GLOBAL: Counter = SYSTEM;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    if std::env::var_os("Board__Database").is_none() {
        return Err("Set Board__Database to a fresh absolute test path".into());
    }
    let config = Config::read()?;
    if !config.database.is_absolute() || config.database.try_exists()? || config.address.port() != 0
    {
        return Err("Use a new absolute database path and an ephemeral loopback port".into());
    }
    let temp = tempfile::tempdir_in(config.database.parent().ok_or("missing test directory")?)?;
    let control = controls(temp.path())?;
    temp.close()?;
    run(config, control)
}

#[tokio::main]
async fn run(config: Config, control: Value) -> Result<()> {
    let address = config.address;
    let app = router(config)?;
    let listener = tokio::net::TcpListener::bind(address).await?;
    println!("BOARD_TEST_URL=http://{}", listener.local_addr()?);
    io::stdout().flush()?;

    let commands = tokio::task::spawn_blocking(move || {
        observe(&control, io::stdin().lock(), io::stdout().lock())
    });
    tokio::select! {
        exited=commands=>exited??,
        result=axum::serve(listener,app)=>result?,
    }
    Ok(())
}

const PREFIX: &str = "BoardMemory/1 ";
fn observe(control: &Value, input: impl io::BufRead, mut output: impl Write) -> io::Result<()> {
    let mut active = None;
    for byte in input.bytes() {
        match (byte?, active) {
            (b'B', None) => {
                active = Some(Observation::begin());
                output.write_all(b"BoardMemory/1 {\"begun\":true}\n")?;
            }
            (b'E', Some(start)) => {
                let observed = Observation::finish(start);
                active = None;
                let rust = observed.rust;
                let result = json!({
                    "allocatedBytes":rust.bytes_allocated,"freedBytes":rust.bytes_deallocated,
                    "allocations":rust.allocations,"reallocations":rust.reallocations,
                    "deallocations":rust.deallocations,
                    "sqlitePeakBytes":observed.sqlite_bytes.peak, "sqliteEndBytes":observed.sqlite_bytes.current,
                    "sqlitePeakBlocks":observed.sqlite_blocks.peak, "sqliteEndBlocks":observed.sqlite_blocks.current
                });
                writeln!(output, "{PREFIX}{result}")?;
            }
            (b'H', None) => {
                let snapshot = live();
                let memory = footprint();
                let result = json!({
                    "liveBytes":snapshot.bytes,"liveBlocks":snapshot.blocks,
                    "platform":std::env::consts::OS,
                    "workingSetBytes":memory["workingSetBytes"],"processPeakBytes":memory["processPeakBytes"],
                    "handles":memory["handles"],"fileDescriptors":descriptors(),
                    "sqliteBytes":snapshot.sqlite_bytes,"sqliteBlocks":snapshot.sqlite_blocks,
                    "configuration":if cfg!(debug_assertions) {"Debug"} else {"Release"},
                    "instrument":"stats_alloc::System","controls":control
                });
                writeln!(output, "{PREFIX}{result}")?;
            }
            _ => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Unexpected memory command",
                ));
            }
        }
        output.flush()?;
    }
    if active.is_some() {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "Unfinished memory window",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counters_have_one_owner_and_cannot_report_a_partial_observation() {
        for commands in ["BB", "E", "BH", "B", "BEE", "Z"] {
            assert!(observe(&Value::Null, commands.as_bytes(), io::sink()).is_err());
        }
    }

    #[test]
    fn diagnostic_stream_uses_the_existing_private_protocol_without_gc_counters() {
        let mut output = Vec::new();
        observe(&Value::Null, &b"HBEH"[..], &mut output).unwrap();
        let text = String::from_utf8(output).unwrap();
        let rows: Vec<Value> = text
            .lines()
            .map(|line| serde_json::from_str(line.strip_prefix(PREFIX).unwrap()).unwrap())
            .collect();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0]["instrument"], "stats_alloc::System");
        assert_eq!(rows[0]["platform"], std::env::consts::OS);
        if cfg!(any(
            target_os = "linux",
            target_os = "windows",
            target_os = "macos"
        )) {
            assert!(rows[0]["workingSetBytes"].as_u64().is_some_and(|n| n > 0));
        }
        if cfg!(target_os = "linux") {
            assert!(rows[0]["fileDescriptors"].as_u64().is_some_and(|n| n > 0));
        }
        assert_eq!(rows[1], json!({"begun":true}));
        assert!(rows[2]["allocatedBytes"].is_u64());
        assert!(rows[2].get("gen0").is_none());
        assert!(rows[3]["liveBlocks"].as_u64().unwrap() > 0);
    }
}

//! Local workspace setup only. Return stable, machine-readable results without private data.
mod framework;
use board_desktop::workspace::Workspace;
use serde_json::{Value, json};
use std::{env, fs, io::ErrorKind, path::Path, process::ExitCode};

type Result<T> = std::result::Result<T, &'static str>;

fn main() -> ExitCode {
    match run() {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(code) => {
            eprintln!("{}", json!({"ok":false,"error":code}));
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<Value> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [help] if help == "--help" => Ok(json!({"commands":[
                "wb-workspace demo --output <new-directory>",
                "wb-workspace framework --python <trusted-python> --root <trusted-checkout> --config <store-config.json> --output <new-directory> [--apply <fingerprint>]",
                "wb-workspace verify --workspace <replica-directory>"
            ],"paths":"absolute","framework":"read-only preview by default"})),
        [cmd, rest @ ..] if cmd == "framework" => framework::run(rest),
        [cmd, flag, path] if cmd == "verify" && flag == "--workspace" => {
            framework::verify(Path::new(path))
        }
        [cmd, flag, path] if cmd == "demo" && flag == "--output" => {
            create(Path::new(path), |stage| {
                let work = Workspace::open(stage).map_err(|_| "workspace_unavailable")?;
                let (id, tasks) = work.create_demo().map_err(|_| "demo_failed")?;
                let snapshot = work.snapshot(id).map_err(|_| "readback_failed")?;
                Ok(
                    json!({"ok":true,"kind":"demo","products":1,"workflows":snapshot.workflows.len(),
                    "cards":snapshot.plan.backlog.items.len(),"tasks":tasks}),
                )
            })
        }
        _ => Err("invalid_arguments"),
    }
}

fn vacant(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err("output_exists"),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(_) => Err("output_unavailable"),
    }
}

/// The regular desktop must never see a half-built workspace. Stage beside the new
/// directory, with owner-only permissions on Unix, then publish on the same volume.
fn create(path: &Path, build: impl FnOnce(&Path) -> Result<Value>) -> Result<Value> {
    if !path.is_absolute() || path.file_name().is_none() {
        return Err("absolute_output_required");
    }
    vacant(path)?;
    let parent = path.parent().ok_or("output_unavailable")?;
    let stage = tempfile::Builder::new()
        .prefix(".wb-setup-")
        .tempdir_in(parent)
        .map_err(|_| "output_unavailable")?;
    let report = build(stage.path())?;
    vacant(path)?;
    fs::rename(stage.path(), path).map_err(|_| "publish_failed")?;
    let _ = stage.keep();
    Ok(report)
}

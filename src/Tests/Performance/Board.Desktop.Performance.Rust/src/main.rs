#[cfg(feature = "window")]
mod window;

use desktop_performance::{Result, SAMPLES, WARMUP, fixture, workspace};
use serde_json::json;
use std::{env, fs, path::Path};
use uuid::Uuid;

#[derive(Debug, PartialEq, Clone, Copy)]
enum Mode {
    Workspace,
    Window,
    LargeWindow,
    Board,
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Self::Workspace => "workspace",
            Self::Window => "window",
            Self::LargeWindow => "large-window",
            Self::Board => "board",
        }
    }

    fn size(self) -> fixture::Size {
        match self {
            Self::Workspace | Self::Window => fixture::STANDARD,
            Self::LargeWindow | Self::Board => fixture::LARGE,
        }
    }
}

fn main() -> Result<()> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    #[cfg(feature = "window")]
    if let [worker, root] = args.as_slice()
        && let Some(mode) = [Mode::Window, Mode::LargeWindow, Mode::Board]
            .into_iter()
            .find(|mode| {
                worker
                    .to_str()
                    .is_some_and(|flag| flag == format!("--{}-worker", mode.name()))
            })
    {
        return window::run_child(Path::new(root), mode);
    }
    const USAGE: &str = concat!(
        "Usage: desktop-performance --data-root <existing scratch directory> ",
        "[--window|--large-window|--board]"
    );
    let [key, root, flags @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    if key != "--data-root" || !Path::new(root).is_dir() {
        return Err(USAGE.into());
    }
    let mode = match flags {
        [] => Mode::Workspace,
        [flag] if flag == "--window" => Mode::Window,
        [flag] if flag == "--large-window" => Mode::LargeWindow,
        [flag] if flag == "--board" => Mode::Board,
        _ => return Err(USAGE.into()),
    };
    let size = mode.size();
    let root = Path::new(root)
        .canonicalize()?
        .join(format!("board-desktop-rust-{}", Uuid::new_v4().simple()));
    fs::create_dir(&root)?;
    let result = if mode != Mode::Workspace {
        #[cfg(not(feature = "window"))]
        return Err("Build desktop-performance with --features window".into());
        #[cfg(feature = "window")]
        window::launch(&root, mode)?
    } else {
        workspace::run(&root)?
    };
    let mode = mode.name();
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

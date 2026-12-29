//! Run each DT-11 scenario in its own native event loop with a disposable workspace.
#[path = "support/actions.rs"]
mod actions;
#[path = "support/picker.rs"]
mod picker;
#[path = "../tests/support/transfer.rs"]
mod transfer;
#[path = "../tests/support/usage.rs"]
mod usage;

use board_desktop::{
    windows::{Editor, Task},
    workspace::Workspace,
};
use std::{env, process::Command};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [] => {
            let executable = env::current_exe()?;
            for scenario in [
                "sprint",
                "calendar",
                "delivery",
                "observation",
                "sources",
                "links",
                "phases",
            ] {
                let result = Command::new(&executable).arg(scenario).status()?;
                assert!(result.success(), "{scenario} failed with {result}");
                println!("PASS DT-11 native {scenario}");
            }
        }
        [mode, root] if matches!(mode.as_str(), "picker-source" | "picker-target") => {
            picker::run(mode == "picker-source", std::path::Path::new(root))?;
        }
        [name] if name == "sprint" => {
            let dir = tempfile::tempdir()?;
            let work = Workspace::open(dir.path())?;
            let change = Editor {
                name: "門診預約".into(),
                ..Default::default()
            }
            .command();
            let receipt = work
                .perform(Task::Example(change.clone()))
                .decision?
                .unwrap();
            assert!(receipt.accepted);
            assert_eq!(work.check(&change)?, Some(receipt));
            let before = work.plan(change.product_id)?;
            actions::run(work, |ui| {
                usage::traverse(ui);
                usage::reschedule(ui);
            })?;
            usage::check_sprint(dir.path(), change.product_id, &before);
        }
        [name] if name == "calendar" => {
            let (dir, work, id) = usage::empty_product();
            actions::run(work, usage::linked_bug)?;
            usage::check_bug(dir.path(), id);
        }
        [name] if name == "delivery" => {
            let (dir, work, id) = usage::fixture();
            actions::run(work, usage::delivery)?;
            usage::check_delivery(dir.path(), id);
        }
        [name] if name == "observation" => {
            let (dir, work, id) = usage::fixture();
            actions::run(work, usage::same_number_in_two_repositories)?;
            usage::check_observations(dir.path(), id);
        }
        [name] if name == "links" => {
            let (dir, work, id) = usage::fixture();
            actions::run(work, usage::quick)?;
            usage::check_quick(dir.path(), id);
        }
        [name] if name == "phases" => {
            let (dir, work, id) = usage::fixture();
            actions::run(work, usage::phases)?;
            usage::check_phases(dir.path(), id);
        }
        [name] if name == "sources" => {
            let (dir, work, id) = usage::fixture();
            actions::run(work, usage::sources)?;
            usage::check_sources(dir.path(), id);
        }
        _ => {
            return Err(
                "Run usage_check without arguments, or with sprint, calendar, delivery, observation, sources, links or phases. Use picker-linux.mjs for system dialogs."
                    .into(),
            );
        }
    }
    Ok(())
}

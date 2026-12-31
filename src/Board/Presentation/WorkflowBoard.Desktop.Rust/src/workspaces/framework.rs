//! Read AICF through its scoped source-store operations, never by replaying work.
mod bridge;
mod catalog;
pub(super) use bridge::run;
mod publication;
mod reader;
#[cfg(test)]
mod tests;

use super::{Path, Result, Value, Workspace, create, fs, json};
use board_composition::desktop::Session;
use catalog::{Head, preview, select};
pub(super) use reader::verify;

trait Source {
    fn read(&mut self, op: &str, args: Value) -> Result<Value>;
}

fn import(source: &mut impl Source, path: &Path, pin: Option<&str>) -> Result<Value> {
    if !path.is_absolute() {
        return Err("absolute_output_required");
    }
    super::vacant(path)?;
    let selected = select(source)?;
    let plan = preview(&selected);
    let Some(expected) = pin else { return Ok(plan) };
    if plan["fingerprint"] != expected {
        return Err("source_changed");
    }
    create(path, |dir| {
        publication::save(dir, source, &selected)?;
        if select(source)? != selected {
            return Err("source_changed");
        }
        // Close every writer before changing the file's role. Reopen it exactly
        // as the desktop will, while failures can still discard the whole batch.
        fs::rename(dir.join(Session::DATABASE), dir.join(Session::SNAPSHOT))
            .map_err(|_| "seal_failed")?;
        let report = verify(dir)?;
        if report["fingerprint"] != expected || report["units"] != selected.len() {
            return Err("readback_failed");
        }
        Ok(report)
    })
}

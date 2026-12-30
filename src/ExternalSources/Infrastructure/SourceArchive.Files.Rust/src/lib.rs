//! Read exactly one local active.json, its pinned catalog, or a content-addressed blob.
//! Never interpret repository locators, user-supplied paths, or external URLs as file paths.
mod snapshot;
use board_wire::{Fault, Result};
use external_sources::source_archive::fixed::{Entry, Files, hex};
pub use snapshot::snapshot_folder;
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

#[derive(Clone)]
pub struct Directory(pub Option<PathBuf>);
fn failed() -> Fault {
    Fault::new("catalog_unavailable", "unavailable")
}
impl Files for Directory {
    fn root_state(&self) -> Option<&'static str> {
        match &self.0 {
            None => Some("unconfigured"),
            Some(p) if !p.is_dir() => Some("directory_missing"),
            _ => None,
        }
    }
    fn read(&self, entry: Entry<'_>) -> Result<Option<Vec<u8>>> {
        let Some(root) = self.0.as_ref() else {
            return Ok(None);
        };
        let relative = match entry {
            Entry::Active => PathBuf::from("active.json"),
            Entry::Catalog(dataset) if hex(dataset, 40) => {
                Path::new("datasets").join(dataset).join("catalog.json")
            }
            Entry::Blob(dataset, hash) if hex(dataset, 40) && hex(hash, 64) => {
                Path::new("datasets").join(dataset).join("blobs").join(hash)
            }
            _ => return Err(Fault::invalid("invalid_dataset")),
        };
        let root = root.canonicalize().map_err(|_| failed())?;
        let mut path = root.clone();
        for component in relative.components() {
            path.push(component);
            match fs::symlink_metadata(&path) {
                Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
                Ok(m) if !m.is_symlink() => {}
                _ => return Err(failed()),
            }
        }
        let file = path.canonicalize().map_err(|_| failed())?;
        if !file.starts_with(root) || !file.is_file() {
            return Err(failed());
        }
        fs::read(file).map(Some).map_err(|_| failed())
    }
}

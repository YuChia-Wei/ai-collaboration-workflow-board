//! Snapshot only an explicitly selected, local source folder. Descendants named
//! by a manifest are never opened. Empty files are retained byte for byte.
use board_wire::{Fault, Result};
use external_sources::source_archive::{FILE, FILES, VERSION, valid_path};
use std::{collections::BTreeMap, fs, io::Read, path::Path};

fn failed(_: std::io::Error) -> Fault {
    Fault::new("source_unavailable", "unavailable")
}

fn safe_entry(path: &Path, root: &Path) -> Result<fs::Metadata> {
    let meta = fs::symlink_metadata(path).map_err(failed)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(Fault::invalid("unsafe_source_path"));
        }
    }
    if meta.is_symlink() || !path.canonicalize().map_err(failed)?.starts_with(root) {
        return Err(Fault::invalid("unsafe_source_path"));
    }
    Ok(meta)
}

pub fn snapshot_folder(folder: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    let root = folder.canonicalize().map_err(failed)?;
    if !safe_entry(folder, &root)?.is_dir() {
        return Err(Fault::invalid("invalid_source_directory"));
    }
    let mut dirs = vec![(root.clone(), String::new(), 0)];
    let mut remaining = VERSION;
    let mut count = 0;
    let mut files = BTreeMap::new();
    while let Some((dir, prefix, depth)) = dirs.pop() {
        safe_entry(&dir, &root)?;
        for entry in fs::read_dir(dir).map_err(failed)? {
            let entry = entry.map_err(failed)?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| Fault::invalid("invalid_path"))?;
            if name.starts_with('.') {
                continue;
            }
            count += 1;
            if count > FILES * 3 || depth >= 64 {
                return Err(Fault::invalid("source_tree_too_large"));
            }
            let key = format!("{prefix}{name}");
            if !valid_path(&key) {
                return Err(Fault::invalid("invalid_path"));
            }
            let path = entry.path();
            let meta = safe_entry(&path, &root)?;
            if meta.is_dir() {
                dirs.push((path, format!("{key}/"), depth + 1));
                continue;
            }
            if !meta.is_file() {
                return Err(Fault::invalid("unsafe_source_path"));
            }
            if files.len() >= FILES {
                return Err(Fault::invalid("too_many_files"));
            }
            let mut bytes = Vec::new();
            let file = fs::File::open(&path).map_err(failed)?;
            file.take(remaining.min(FILE) as u64 + 1)
                .read_to_end(&mut bytes)
                .map_err(failed)?;
            if bytes.len() > FILE {
                return Err(Fault::invalid("file_too_large"));
            }
            remaining = remaining
                .checked_sub(bytes.len())
                .ok_or(Fault::invalid("version_too_large"))?;
            if bytes.len() as u64 != meta.len() || safe_entry(&path, &root)?.len() != meta.len() {
                return Err(Fault::conflict("source_changed"));
            }
            files.insert(key, bytes);
        }
    }
    Ok(files)
}

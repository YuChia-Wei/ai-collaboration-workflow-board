use super::{Error, Intent, OpenError, RecordSet, Result, Workspace};
use board_composition::work_records::{Record, hex, portable::preflight};
use serde_json::Value;
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};
use uuid::Uuid;

pub const ARCHIVE_LIMIT: usize = 30_000_000;
pub fn read(path: &Path, limit: usize) -> Result<Vec<u8>> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(OpenError::Invalid("請選擇一般檔案。").into());
    }
    let file = File::open(path)?;
    let mut bytes = vec![];
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(OpenError::Invalid("超過檔案大小上限。").into());
    }
    Ok(bytes)
}
/// Publish only the fully written temporary file and never replace the source,
/// another export or a workspace database selected by mistake.
pub fn save_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let path = std::path::absolute(path)?;
    let parent = path.parent().ok_or(Error::Mismatch)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist_noclobber(path).map_err(|e| e.error)?;
    Ok(())
}

pub struct Transfer {
    pub manifest: Value,
    pub product: Uuid,
    pub namespace: String,
    pub principal: String,
    pub empty: bool,
    pub source_principals: Vec<String>,
    package: Record,
}
impl Transfer {
    pub fn confirm(self) -> Result<Intent> {
        if !self.empty {
            return Err(OpenError::Conflict("restore_requires_new_store").into());
        }
        Ok(Intent::Restore {
            product: self.product,
            namespace: self.namespace,
            operation: Uuid::new_v4(),
            archive: self.package,
        })
    }
}

impl Workspace {
    pub fn preflight(&self, product: Uuid, ns: &str, raw: &[u8]) -> Result<Transfer> {
        if raw.len() > ARCHIVE_LIMIT {
            return Err(OpenError::Invalid("超過套件大小上限。").into());
        }
        let a = RecordSet::Portable(ns.into()).access(product, self.session.principal())?;
        let package = Record::parse(raw)?;
        preflight(&package)?;
        if package["manifest"]["namespace"] != ns {
            return Err(OpenError::Invalid("namespace_mismatch").into());
        }
        let source_principals = package["payload"]["role_mapping"]
            .as_array()
            .ok_or(Error::Mismatch)?
            .iter()
            .map(|g| {
                g["principal"]
                    .as_str()
                    .ok_or(Error::Mismatch)
                    .map(str::to_owned)
            })
            .collect::<Result<Vec<_>>>()?;
        if source_principals.contains(&a.principal) {
            return Err(OpenError::Invalid("explicit_rebinding_required").into());
        }
        Ok(Transfer {
            manifest: package["manifest"].clone().into_display(),
            product,
            namespace: ns.into(),
            empty: self.session.board().records(&a).empty()?,
            principal: a.principal,
            source_principals,
            package,
        })
    }
    pub fn export(&self, product: Uuid, ns: &str) -> Result<Record> {
        let a = RecordSet::Portable(ns.into()).access(product, self.session.principal())?;
        let archive = self.session.board().export_records(&a)?;
        preflight(&archive)?;
        Ok(archive)
    }
    pub fn export_file(&self, product: Uuid, ns: &str, path: &Path) -> Result<Value> {
        let package = self.export(product, ns)?;
        let bytes = serde_json::to_vec(&package).map_err(OpenError::from)?;
        if bytes.len() > ARCHIVE_LIMIT {
            return Err(OpenError::Invalid("套件超過 30 MB，無法在本機預檢。").into());
        }
        save_new(path, &bytes)?;
        Ok(package["manifest"].clone().into_display())
    }
    pub fn attachment(&self, product: Uuid, ns: &str, hash: &str) -> Result<Vec<u8>> {
        let a = RecordSet::Portable(ns.into()).access(product, self.session.principal())?;
        let bytes = self
            .session
            .board()
            .records(&a)
            .blob(hash)?
            .ok_or(OpenError::Missing("blob_not_found"))?;
        if hex(&bytes) != hash {
            return Err(Error::Mismatch);
        }
        Ok(bytes)
    }
}

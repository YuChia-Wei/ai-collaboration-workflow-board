use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use board_wire::{Fault, MAX_INTEGER, canonical, digest};
use serde_json::{Value, json};
use std::collections::HashMap;

type ResultOf<S, T> = Result<T, <S as Archive>::Error>;

/// Scoped to one owner, local personal store, registered product and transaction.
pub trait Archive {
    type Error: From<Fault>;
    fn receipt(&self, id: &str) -> Result<Option<Value>, Self::Error>;
    fn record(&self, id: &str, receipt: &Value) -> Result<(), Self::Error>;
    fn head(&self, key: Key<'_>) -> Result<i64, Self::Error>;
    fn version(&self, key: Key<'_>) -> Result<Option<Version>, Self::Error>;
    fn stage(&self, key: Key<'_>, manifest: &Manifest<'_>) -> Result<(), Self::Error>;
    fn put(&self, key: Key<'_>, path: &str, chunk: &Chunk) -> Result<(), Self::Error>;
    fn chunk(&self, key: Key<'_>, path: &str, index: usize) -> Result<Option<Chunk>, Self::Error>;
    fn chunks(&self, key: Key<'_>, path: &str) -> Result<Vec<Chunk>, Self::Error>;
    fn publish(&self, key: Key<'_>, revision: i64) -> Result<(), Self::Error>;
    fn page(
        &self,
        reference: &Value,
        limit: usize,
        cursor: Option<&str>,
    ) -> Result<Value, Self::Error>;
}

pub fn execute<S: Archive>(
    store: &S,
    reference: &Value,
    cmd: Command<'_>,
    fingerprint: &str,
) -> ResultOf<S, Value> {
    if let Some(previous) = store.receipt(cmd.id)? {
        if previous["request_digest"] != fingerprint {
            return Err(Fault::conflict("operation_payload_conflict").into());
        }
        if !cmd.matches_receipt(reference, &previous) {
            return Err(Fault::new("storage_unavailable", "unavailable").into());
        }
        return Ok(previous);
    }
    let key = cmd.key;
    let mut revision = store.head(key)?;
    let accepted = revision == cmd.expected;
    if accepted {
        revision = apply_change(store, key, cmd.change, revision)?;
    }
    let receipt = json!({"project_ref":reference,"command":cmd.name,"operation_id":cmd.id,
        "source_id":key.source,"workflow_id":key.workflow,"source_revision":key.version,
        "accepted":accepted,"request_digest":fingerprint,"error":(!accepted).then_some("revision_conflict"),
        "expected_revision":cmd.expected,"revision":revision});
    store.record(cmd.id, &receipt)?;
    Ok(receipt)
}

pub(super) fn apply_change<S: Archive>(
    store: &S,
    key: Key<'_>,
    change: Change<'_>,
    mut revision: i64,
) -> ResultOf<S, i64> {
    let existing = store.version(key)?;
    match change {
        Change::Begin(manifest) => {
            if let Some(found) = existing {
                if found.hash != manifest.hash || found.manifest != *manifest.original {
                    return Err(Fault::conflict("immutable_conflict").into());
                }
            } else {
                store.stage(key, &manifest)?
            }
        }
        Change::Put(chunks) => {
            let v = existing.ok_or(Fault::missing("version_not_found"))?;
            let manifest = stored(&v, key)?;
            for (path, chunk) in chunks {
                let file = manifest
                    .file(path)
                    .ok_or(Fault::invalid("unknown_file_path"))?;
                let size = file
                    .chunk_size(chunk.index)
                    .ok_or(Fault::invalid("invalid_chunk_index"))?;
                if chunk.content.len() != size {
                    return Err(Fault::invalid("invalid_chunk_size").into());
                }
                if let Some(old) = store.chunk(key, path, chunk.index)? {
                    if old != chunk {
                        return Err(Fault::conflict("chunk_conflict").into());
                    }
                } else if v.revision.is_some() {
                    return Err(Fault::conflict("immutable_conflict").into());
                } else {
                    store.put(key, path, &chunk)?;
                }
            }
        }
        Change::Activate(hash) => {
            let v = existing.ok_or(Fault::missing("version_not_found"))?;
            if v.hash != hash {
                return Err(Fault::conflict("manifest_hash_mismatch").into());
            }
            if v.revision.is_some() {
                return Err(Fault::conflict("immutable_version").into());
            }
            for file in stored(&v, key)?.files {
                file.verify(store.chunks(key, file.path)?)?;
            }
            if revision >= MAX_INTEGER as i64 {
                return Err(Fault::conflict("revision_overflow").into());
            }
            revision += 1;
            store.publish(key, revision)?;
        }
    }
    Ok(revision)
}
pub(super) fn stored<'a>(v: &'a Version, key: Key<'_>) -> board_wire::Result<Manifest<'a>> {
    Manifest::verify(&v.manifest, &v.hash, key.workflow)
        .map_err(|_| Fault::conflict("corrupt_content"))
}

pub fn query<S: Archive>(
    store: &S,
    reference: &Value,
    op: Operation<'_>,
    can_plan: bool,
) -> ResultOf<S, Value> {
    let (key, read) = match op {
        Operation::Capabilities => return Ok(capabilities(reference, can_plan)),
        Operation::List { limit, cursor } => return store.page(reference, limit, cursor),
        Operation::Receipt(id) => {
            let mut result = json!({"project_ref":reference,"operation_id":id,"outcome":"unknown"});
            if let Some(receipt) = store.receipt(id)? {
                result["outcome"] = if receipt["accepted"] == true {
                    "accepted"
                } else {
                    "rejected"
                }
                .into();
                result["receipt"] = receipt;
            }
            return Ok(result);
        }
        Operation::Command(_) => return Err(Fault::invalid("unknown_query").into()),
        Operation::Read(key, read) => (key, read),
    };
    let version = store
        .version(key)?
        .filter(|v| v.revision.is_some())
        .ok_or(Fault::missing("version_not_found"))?;
    let manifest = stored(&version, key).map_err(|_| Fault::new("corrupt_content", "internal"))?;
    let mut out = json!({"project_ref":reference,"source_id":key.source,"workflow_id":key.workflow,
        "source_revision":key.version,"revision":version.revision,"manifest_hash":version.hash,"complete":true});
    let chunk = |location: Location| -> ResultOf<S, Value> {
        let Location { path, index } = location;
        let file = manifest
            .file(path)
            .ok_or(Fault::missing("file_not_found"))?;
        let len = file
            .chunk_size(index)
            .ok_or(Fault::missing("chunk_not_found"))?;
        let part = store
            .chunk(key, path, index)?
            .ok_or(Fault::missing("chunk_not_found"))?;
        if len != part.content.len() || part.hash != digest(&part.content) {
            return Err(Fault::new("corrupt_content", "internal").into());
        }
        Ok(
            json!({"path":path,"index":index,"chunk_hash":part.hash,"content_base64":STANDARD.encode(&part.content)}),
        )
    };
    match read {
        Read::Metadata => {
            out["file_count"] = manifest.files.len().into();
            out["total_bytes"] = manifest.bytes.into();
            out["metadata"] = manifest.original.clone();
            out["metadata"]
                .as_object_mut()
                .unwrap()
                .shift_remove("files");
        }
        Read::Manifest { offset, limit } => {
            out["offset"] = offset.into();
            out["total"] = manifest.files.len().into();
            out["has_more"] = (offset + limit < manifest.files.len()).into();
            out["files"] = manifest.original["files"]
                .as_array()
                .unwrap()
                .iter()
                .skip(offset)
                .take(limit)
                .cloned()
                .collect();
        }
        Read::Board { offset, limit } => {
            let mut files = HashMap::new();
            for file in manifest.files {
                let bytes = file
                    .verify(store.chunks(key, file.path)?)
                    .map_err(|f| Fault::new(f.error, "internal"))?;
                files.insert(file.path, bytes);
            }
            return Ok(project(out, manifest.original, &files, offset, limit)?);
        }
        Read::Chunk(loc) => out
            .as_object_mut()
            .unwrap()
            .extend(chunk(loc)?.as_object().unwrap().clone()),
        Read::Batch(refs, max) => {
            let parts = refs
                .iter()
                .copied()
                .map(chunk)
                .collect::<Result<Vec<_>, _>>()?;
            let remaining: Vec<_> = refs
                .iter()
                .map(|l| json!({"path":l.path,"index":l.index}))
                .collect();
            let mut taken = 0;
            for i in 0..parts.len() {
                let mut trial = out.clone();
                trial["chunks"] = json!(&parts[..=i]);
                trial["remaining"] = json!(&remaining[i + 1..]);
                trial["has_more"] = (i + 1 < refs.len()).into();
                if canonical(&trial).len() > max {
                    break;
                }
                taken += 1;
            }
            if taken == 0 {
                return Err(Fault::new("response_too_large", "limit_exceeded").into());
            }
            out["chunks"] = json!(&parts[..taken]);
            out["remaining"] = json!(&remaining[taken..]);
            out["has_more"] = (taken < refs.len()).into();
        }
    }
    Ok(out)
}

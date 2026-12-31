//! In-process publication uses the same immutable files and activation receipt as
//! the incremental wire protocol. The caller provides one transaction for the bundle.
use super::{
    application::{apply_change, stored},
    *,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use board_wire::{Fault, Result, canonical, digest};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Identity {
    pub source: String,
    pub workflow: String,
    pub version: String,
}

impl Identity {
    pub fn key(&self) -> Key<'_> {
        Key {
            source: &self.source,
            workflow: &self.workflow,
            version: &self.version,
        }
    }

    pub fn payload(&self) -> Value {
        json!({"source_id":self.source,"workflow_id":self.workflow,"source_revision":self.version})
    }
}

#[derive(Debug)]
pub struct VersionInfo {
    pub identity: Identity,
    /// Display-only identity supplied by the source. Different namespaces may
    /// share this value. Always address reads by the mapped Identity.
    pub original_id: Option<String>,
    pub file_count: u32,
    pub current: bool,
    pub revision: i64,
    pub hash: String,
    pub title: String,
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct Publication {
    pub product: Uuid,
    pub identity: Identity,
    pub title: String,
    pub status: String,
    pub expected: i64,
    pub operation: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    activation: Value,
    manifest: Value,
    contents: Vec<String>,
}

impl Publication {
    pub fn prepare(self, files: BTreeMap<String, Vec<u8>>) -> Result<Bundle> {
        if self.operation.is_nil()
            || self.product.is_nil()
            || self.title.trim().is_empty()
            || self.status.trim().is_empty()
            || files.is_empty()
        {
            return Err(Fault::invalid("incomplete_publication"));
        }
        let mut records = Vec::with_capacity(files.len());
        let mut contents = Vec::with_capacity(files.len());
        let mut total = 0;
        if files.len() > FILES {
            return Err(Fault::invalid("too_many_files"));
        }
        for (path, bytes) in files {
            if bytes.len() > FILE {
                return Err(Fault::invalid("file_too_large"));
            }
            total += bytes.len();
            if total > VERSION {
                return Err(Fault::invalid("version_too_large"));
            }
            records.push(
                json!({"path":path,"mode":"100644","size":bytes.len(),"sha256":digest(&bytes)}),
            );
            contents.push(STANDARD.encode(&bytes));
        }
        let manifest = json!({"source":{"id":self.identity.source},
            "workflow":{"id":self.identity.workflow,"title":self.title,"status":self.status},"files":records});
        let mut payload = self.identity.payload();
        payload["manifest_hash"] = digest(canonical(&manifest)).into();
        let activation = json!({"service_contract_version":PROFILE,"schema_version":"1.0",
            "project_ref":{"store_id":"local","namespace":"personal","project_id":self.product},
            "command":"replica.activate","operation_id":self.operation,
            "expected_revision":self.expected,"payload":payload});
        let bundle = Bundle {
            activation,
            manifest,
            contents,
        };
        bundle.validate()?;
        Ok(bundle)
    }
}

impl Bundle {
    pub fn activation(&self) -> &Value {
        &self.activation
    }
    pub fn manifest(&self) -> &Value {
        &self.manifest
    }

    /// Journal bytes are untrusted even when the operation is already known.
    pub fn validate(&self) -> Result<()> {
        self.verified().map(|_| ())
    }
    fn verified(&self) -> Result<(Manifest<'_>, Vec<(&str, Chunk)>)> {
        let request = Request::parse(&self.activation, false)?;
        let Operation::Command(Command {
            key,
            change: Change::Activate(hash),
            ..
        }) = request.operation
        else {
            return Err(Fault::invalid("invalid_publication"));
        };
        let manifest = Manifest::verify(&self.manifest, hash, key.workflow)?;
        if manifest.files.len() != self.contents.len()
            || self.manifest["source"]["id"] != key.source
        {
            return Err(Fault::invalid("invalid_publication"));
        }
        let mut chunks = vec![];
        for (file, encoded) in manifest.files.iter().zip(&self.contents) {
            if encoded.len() != file.size.div_ceil(3) * 4 {
                return Err(Fault::invalid("invalid_file_size"));
            }
            let raw = STANDARD
                .decode(encoded)
                .map_err(|_| Fault::invalid("invalid_base64"))?;
            if raw.len() != file.size || file.hash != digest(&raw) {
                return Err(Fault::conflict("file_hash_mismatch"));
            }
            for (index, part) in raw.chunks(CHUNK).enumerate() {
                chunks.push((
                    file.path,
                    Chunk {
                        index,
                        hash: digest(part),
                        content: part.to_vec(),
                    },
                ));
            }
        }
        Ok((manifest, chunks))
    }

    pub fn publish<S: Archive>(
        &self,
        store: &S,
        owner: &str,
        actor: &Value,
    ) -> std::result::Result<Value, S::Error> {
        let (manifest, chunks) = self.verified()?;
        let request = Request::parse(&self.activation, false)?;
        let Operation::Command(cmd) = request.operation else {
            return Err(Fault::invalid("invalid_publication").into());
        };
        if store.receipt(cmd.id)?.is_none() && store.head(cmd.key)? == cmd.expected {
            apply_change(store, cmd.key, Change::Begin(manifest), cmd.expected)?;
            apply_change(store, cmd.key, Change::Put(chunks), cmd.expected)?;
        }
        let fingerprint = request_digest(&self.activation, owner, actor);
        execute(store, request.reference, cmd, &fingerprint)
    }
}

pub fn read_file<S: Archive>(
    store: &S,
    key: Key<'_>,
    path: &str,
) -> std::result::Result<Vec<u8>, S::Error> {
    let version = store
        .version(key)?
        .filter(|v| v.revision.is_some())
        .ok_or(Fault::missing("version_not_found"))?;
    let manifest = stored(&version, key)?;
    let file = manifest
        .file(path)
        .ok_or(Fault::missing("file_not_found"))?;
    Ok(file.verify(store.chunks(key, path)?)?)
}

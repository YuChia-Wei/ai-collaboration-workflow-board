use super::{Head, Path, Result, Source, Value, Workspace, json};
use board_composition::{
    product_registry::{Action, Change, Request},
    source_archive::{self, BATCH, CHUNK, Identity, MAX_REQUEST},
};
use board_desktop::workspace::Intent;
use board_wire::canonical;
use uuid::Uuid;

pub(super) fn save(dir: &Path, source: &mut impl Source, units: &[Head]) -> Result<()> {
    let work = Workspace::open(dir).map_err(|_| "workspace_unavailable")?;
    let product = Uuid::new_v4();
    let receipt = work
        .change(&Change {
            action: Action::Create,
            product_id: product,
            request: Request {
                operation_id: Uuid::new_v4(),
                expected_revision: 0,
                name: "Framework 工作紀錄 · 唯讀".into(),
            },
        })
        .map_err(|_| "product_failed")?;
    if !receipt.accepted {
        return Err("product_failed");
    }
    let target = Target {
        work,
        project: json!({"store_id":"local","namespace":"personal","project_id":product}),
    };
    for head in units {
        target.save_one(source, head)?;
    }
    Ok(())
}

struct Target {
    work: Workspace,
    project: Value,
}

impl Target {
    fn commit(&self, key: &Identity, operation: &str, extra: Value) -> Result<()> {
        let mut payload = key.payload();
        if let (Value::Object(target), Value::Object(values)) = (&mut payload, extra) {
            target.extend(values);
        }
        let intent = Intent::Replica(
            json!({"service_contract_version":source_archive::PROFILE,"schema_version":"1.0",
            "project_ref":self.project,"operation_id":Uuid::new_v4(),"expected_revision":0,
            "command":operation,"payload":payload}),
        );
        let receipt = self.work.submit(&intent).map_err(|_| "replica_rejected")?;
        self.work
            .acknowledge(&intent, &receipt)
            .map_err(|_| "receipt_unconfirmed")?;
        if receipt["accepted"] != true
            || receipt["revision"] != u64::from(operation == "replica.activate")
        {
            return Err("replica_rejected");
        }
        Ok(())
    }

    fn save_one(&self, source: &mut impl Source, head: &Head) -> Result<()> {
        let manifest = head.read(source)?;
        let key = &head.key;
        let snapshot = head.snapshot_id();
        self.commit(
            key,
            "replica.begin",
            json!({"manifest_hash":head.hash,"manifest":manifest}),
        )?;
        let files = manifest["files"].as_array().ok_or("invalid_manifest")?;
        let mut batch = Vec::new();
        let mut encoded = 0;
        // Leave room for project, operation, version and envelope keys. The domain
        // enforces the complete request limit again before staging any bytes.
        for file in files {
            let size = file["size"].as_u64().ok_or("invalid_manifest")? as usize;
            for index in 0..size.div_ceil(CHUNK) {
                let mut chunk = source.read(
                    "source-chunk",
                    json!({
                        "snapshot_id":snapshot,"path":file["path"],"index":index
                    }),
                )?;
                if chunk["snapshot_id"] != snapshot
                    || chunk["index"] != index
                    || chunk["path"] != file["path"]
                {
                    return Err("chunk_identity_mismatch");
                }
                let item = json!({"path":file["path"],"index":index,"content_base64":chunk["content_base64"].take(),
                    "chunk_hash":chunk["chunk_hash"].take()});
                let length = canonical(&item).len() + 1;
                if length > MAX_REQUEST - 4096 {
                    return Err("chunk_too_large");
                }
                if batch.len() == BATCH || encoded + length > MAX_REQUEST - 4096 {
                    self.commit(key, "replica.chunk.put", json!({"chunks":batch}))?;
                    batch.clear();
                    encoded = 0;
                }
                // replica.chunk.put checks the raw index, expected size and chunk
                // digest. Activation verifies the entire file, including empty files.
                batch.push(item);
                encoded += length;
            }
        }
        if !batch.is_empty() {
            self.commit(key, "replica.chunk.put", json!({"chunks":batch}))?;
        }
        self.commit(key, "replica.activate", json!({"manifest_hash":head.hash}))
    }
}

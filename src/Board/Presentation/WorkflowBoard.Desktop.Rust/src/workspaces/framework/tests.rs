use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use board_composition::source_archive::CHUNK;
use board_wire::{canonical, digest};
use serde_json::json;
use std::collections::BTreeMap;

struct Fixture {
    units: Vec<Value>,
    files: BTreeMap<(String, String), Vec<u8>>,
    fault: &'static str,
    lists: usize,
}

impl Fixture {
    fn new(fault: &'static str) -> Self {
        let mut fixture = Self {
            units: vec![],
            files: BTreeMap::new(),
            fault,
            lists: 0,
        };
        // Same human ID in two families, different mapped units. Include data that
        // could never be faithfully represented by harvested task cards.
        fixture.add(
            "native-workflow",
            "_native/state.json",
            br#"{"tasks":[{"id":"n","title":"private-title","result":{"summary":"done"}}]}"#,
            true,
        );
        fixture.add(
            "archive-workflow",
            "tasks/a.json",
            br#"{"id":"h","title":"prior"}"#,
            false,
        );
        fixture.add("archive-root-index", "index.md", b"# index", false);
        fixture
    }

    fn add(&mut self, kind: &str, path: &str, bytes: &[u8], binary: bool) {
        let id = "same-original";
        let remote = format!("unit-{}", &digest(format!("{kind}\0{id}"))[7..]);
        let mut files = vec![(path, bytes.to_vec()), ("empty.txt", Vec::new())];
        if binary {
            files.push(("attachments/raw.bin", vec![0xff; CHUNK * 4 + 31]));
        }
        let mut source = json!({"kind":kind,"original_workflow_id":id,"mapping_version":"source-store-mapping/1",
            "extension":{"keep":true}});
        if binary {
            source["native_revision"] = json!(digest(bytes));
        } else {
            source["repository_id"] = json!("ai-collaboration-framework");
        }
        let manifest = json!({"source":source,
            "workflow":{"id":remote,"kind":kind,"original_id":id,"title":"private-title","status":"completed"},
            "files":files.iter().map(|(name,body)| json!({"path":name,"size":body.len(),"mode":"100755","sha256":digest(body)})).collect::<Vec<_>>()});
        let snapshot = format!("snapshot-{}", &digest(canonical(&manifest))[7..]);
        let revision = if binary {
            format!("native-{}", &digest(bytes)[7..])
        } else {
            snapshot.clone()
        };
        self.units.push(json!({"snapshot_id":snapshot,"kind":kind,"workflow_id":id,"remote_workflow_id":remote,
            "source_revision":revision,"title":"private-title","original_status":"completed","manifest":manifest}));
        for (name, body) in files {
            self.files.insert((snapshot.clone(), name.into()), body);
        }
    }
}
impl Source for Fixture {
    fn read(&mut self, op: &str, args: Value) -> Result<Value> {
        let native = &self.units[0];
        let identity = json!({"workflow_ref":{"provider_id":"local","store_id":"framework-workflows","workflow_id":"same-original"},
            "revision":native["manifest"]["source"]["native_revision"]});
        match op {
            "find" => Ok(json!({"items":[identity],"next_offset":null})),
            "context" => {
                if self.fault == "context" {
                    return Ok(json!({"revision":"other"}));
                }
                Ok(identity)
            }
            "source-list" => {
                let offset = args["offset"].as_u64().unwrap() as usize;
                if offset == 0 {
                    self.lists += 1;
                }
                let mut unit = self.units[offset].clone();
                unit.as_object_mut().unwrap().remove("manifest");
                if self.fault == "moved" && self.lists > 1 && offset == 1 {
                    unit["snapshot_id"] = json!(format!("snapshot-{}", "b".repeat(64)));
                    unit["source_revision"] = unit["snapshot_id"].clone();
                }
                if self.fault == "duplicate" && offset == 1 {
                    unit = self.units[0].clone();
                }
                let next = (offset + 1 < self.units.len()).then_some(offset + 1);
                Ok(
                    json!({"items":[unit],"next_offset":if self.fault=="cursor"{Some(offset)}else{next}}),
                )
            }
            "source-read" => {
                let mut unit = self
                    .units
                    .iter()
                    .find(|h| h["snapshot_id"] == args["snapshot_id"])
                    .unwrap()
                    .clone();
                if self.fault == "manifest" {
                    unit["manifest"]["source"]["extension"]["keep"] = json!(false);
                }
                Ok(unit)
            }
            "source-chunk" => {
                let key = (
                    args["snapshot_id"].as_str().unwrap().to_owned(),
                    args["path"].as_str().unwrap().to_owned(),
                );
                let n = args["index"].as_u64().unwrap() as usize;
                let mut bytes = self.files[&key].chunks(CHUNK).nth(n).unwrap().to_vec();
                if self.fault == "file" {
                    bytes[0] ^= 1;
                }
                let mut response = json!({"snapshot_id":args["snapshot_id"],"index":n,"path":args["path"],
                    "chunk_hash":digest(&bytes),"content_base64":STANDARD.encode(bytes)});
                match self.fault {
                    "wrong_scope" => response["snapshot_id"] = json!("other"),
                    "corrupt" => response["chunk_hash"] = json!(digest([])),
                    "short" => response["content_base64"] = json!(""),
                    "interrupted" => return Err("interrupted"),
                    _ => {}
                }
                Ok(response)
            }
            _ => panic!("unexpected operation {op}"),
        }
    }
}

#[test]
fn preview_is_read_only_and_the_accepted_batch_round_trips_without_replaying_history() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("replicas");
    let mut source = Fixture::new("");
    let preview = import(&mut source, &path, None).unwrap();
    assert!(!path.exists());
    assert_eq!(preview["units"], 3);
    assert!(!preview.to_string().contains("private-title"));
    let token = preview["fingerprint"].as_str().unwrap();
    let report = import(&mut source, &path, Some(token)).unwrap();
    assert_eq!(report["files"], 7);
    assert_eq!(report["tasks"], 2);
    assert_eq!(report["results"], 1);
    assert_eq!(report["fingerprint"], token);
    assert!(!report.to_string().contains("private-title"));
    assert_eq!(verify(&path).unwrap(), report);
    assert!(import(&mut source, &path, Some(token)).is_err());
    let workspace = Workspace::open(&path).unwrap();
    assert!(workspace.is_read_only());
    let product = workspace.products().unwrap()[0].id;
    assert!(workspace.snapshot(product).unwrap().workflows.is_empty());
    assert!(workspace.intents(product).unwrap().is_empty());
    for unit in &source.units {
        let entry = workspace
            .versions(product)
            .unwrap()
            .into_iter()
            .find(|v| v.identity.workflow == unit["remote_workflow_id"])
            .unwrap();
        assert_eq!(entry.hash, digest(canonical(&unit["manifest"])));
        assert_eq!(entry.original_id.as_deref(), Some("same-original"));
        assert_eq!(
            entry.file_count as usize,
            unit["manifest"]["files"].as_array().unwrap().len()
        );
        for f in unit["manifest"]["files"].as_array().unwrap() {
            let name = f["path"].as_str().unwrap();
            let expected = &source.files[&(
                unit["snapshot_id"].as_str().unwrap().to_owned(),
                name.into(),
            )];
            assert_eq!(
                workspace
                    .version_file(product, &entry.identity, name)
                    .unwrap(),
                *expected
            );
        }
    }
}

#[test]
fn stale_or_damaged_batches_leave_no_published_or_partial_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("copy");
    let token = import(&mut Fixture::new(""), &path, None).unwrap()["fingerprint"].clone();
    for fault in [
        "manifest",
        "moved",
        "context",
        "cursor",
        "duplicate",
        "wrong_scope",
        "corrupt",
        "file",
        "short",
        "interrupted",
    ] {
        let result = import(&mut Fixture::new(fault), &path, token.as_str());
        assert!(result.is_err(), "{fault}");
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0, "{fault}");
    }
    assert!(import(&mut Fixture::new(""), &path, Some("wrong")).is_err());
    assert!(verify(&path).is_err());
    assert!(!path.exists());
}

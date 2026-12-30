//! A fixed catalog is always rechecked against its active manifest. It has no write port.
mod actions;
mod filters;
use base64::{Engine, engine::general_purpose::STANDARD};
use board_wire::{Fault, Result, digest};
pub use filters::Filter;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashSet};

pub enum Entry<'a> {
    Active,
    Catalog(&'a str),
    Blob(&'a str, &'a str),
}
pub trait Files {
    fn root_state(&self) -> Option<&'static str>;
    fn read(&self, entry: Entry<'_>) -> Result<Option<Vec<u8>>>;
}
pub fn hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}
fn normalized(s: &str) -> Option<&str> {
    let value = s.strip_prefix("sha256:").unwrap_or(s);
    hex(value, 64).then_some(value)
}
fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn error(code: &'static str) -> Fault {
    Fault::new(code, "unavailable")
}
fn corrupt() -> Fault {
    error("catalog_corrupt")
}
fn object(bytes: &[u8]) -> Result<Value> {
    serde_json::from_slice::<Value>(bytes)
        .ok()
        .filter(Value::is_object)
        .ok_or_else(corrupt)
}
#[derive(Clone)]
pub struct Catalog<T>(pub T);
struct Snapshot {
    dataset: String,
    hash: String,
    available: bool,
    workflows: Vec<Value>,
    sources: BTreeSet<String>,
    documents: usize,
}

enum Loaded {
    Missing(Value),
    Ready(Snapshot),
}
fn absent(reason: &str, dataset: Option<&str>, manifest: Option<&str>) -> Loaded {
    let configured = reason != "unconfigured";
    Loaded::Missing(
        json!({"available":false,"configured":configured,"reason":reason,
        "state":if configured{"missing"}else{"unconfigured"},"projection_available":false,"raw_fallback":false,
        "dataset":dataset,"source_commit":null,"manifest_hash":manifest,"sources":[],"workflow_count":null,"document_count":null}),
    )
}

impl<T: Files> Catalog<T> {
    fn load(&self) -> Result<Loaded> {
        if let Some(reason) = self.0.root_state() {
            return Ok(absent(reason, None, None));
        }
        let Some(active) = self.0.read(Entry::Active)? else {
            return Ok(absent("active_manifest_missing", None, None));
        };
        let active = object(&active)?;
        let dataset = text(&active["dataset"]);
        let hash = text(&active["manifest_hash"]);
        if !hex(dataset, 40) || !super::valid_hash(hash) {
            return Err(corrupt());
        }
        let Some(bytes) = self.0.read(Entry::Catalog(dataset))? else {
            return Ok(absent("catalog_missing", Some(dataset), Some(hash)));
        };
        if digest(&bytes) != hash {
            return Err(error("digest_mismatch"));
        }
        let mut catalog = object(&bytes)?;
        if catalog["source_commit"] != dataset {
            return Err(error("commit_mismatch"));
        }
        let mut ids = HashSet::new();
        let mut paths = HashSet::new();
        let mut sources = BTreeSet::new();
        let mut workflows = Vec::new();
        let mut documents = 0;
        let Value::Object(raw) = catalog["workflows"].take() else {
            return Err(corrupt());
        };
        for (map_id, mut wf) in raw {
            if !wf.is_object() {
                return Err(corrupt());
            }
            let id = wf["id"].as_str().unwrap_or(&map_id).to_owned();
            let source = &wf["source"];
            let repo = text(&source["repo"]);
            let path = text(&source["path"]);
            let commit = text(&source["commit"]);
            if !commit.is_empty() && commit != dataset {
                return Err(error("commit_mismatch"));
            }
            if id.trim().is_empty()
                || !ids.insert((repo.to_owned(), id.clone()))
                || !path.is_empty() && !paths.insert((repo.to_owned(), path.to_owned()))
            {
                return Err(corrupt());
            }
            if !repo.is_empty() {
                sources.insert(repo.to_owned());
            }
            wf["id"] = id.into();
            if !wf["status"].is_string() {
                wf["status"] = Value::Null;
            }
            let count = validate_documents(&wf["documents"])?;
            documents += count;
            wf["document_count"] = count.into();
            actions::project(&mut wf);
            workflows.push(wf);
        }
        workflows.sort_by(|a, b| {
            text(&a["source"]["repo"])
                .encode_utf16()
                .cmp(text(&b["source"]["repo"]).encode_utf16())
                .then_with(|| {
                    text(&a["id"])
                        .encode_utf16()
                        .cmp(text(&b["id"]).encode_utf16())
                })
        });
        let available = catalog["projection_available"] != false
            && catalog["projection_missing"] != true
            && catalog["workflow_count"]
                .as_i64()
                .is_none_or(|n| n == workflows.len() as i64)
            && catalog["document_count"]
                .as_i64()
                .is_none_or(|n| n == documents as i64);
        if !available {
            for wf in &mut workflows {
                wf["projection_missing"] = true.into();
            }
        }
        Ok(Loaded::Ready(Snapshot {
            dataset: dataset.into(),
            hash: hash.into(),
            available,
            workflows,
            sources,
            documents,
        }))
    }
    fn require(&self) -> Result<Snapshot> {
        match self.load()? {
            Loaded::Ready(snapshot) => Ok(snapshot),
            Loaded::Missing(_) => Err(error("catalog_unavailable")),
        }
    }
    pub fn status(&self) -> Result<Value> {
        Ok(match self.load()? {
            Loaded::Missing(v) => v,
            Loaded::Ready(s) => {
                json!({"available":true,"configured":true,"state":if s.workflows.is_empty(){"empty"}else{"ready"},
                "projection_available":s.available,"raw_fallback":!s.available,"dataset":s.dataset,"source_commit":s.dataset,
                "manifest_hash":s.hash,"sources":s.sources,"workflow_count":s.workflows.len(),"document_count":s.documents})
            }
        })
    }
    pub fn list(&self, filter: &Filter) -> Result<Value> {
        Ok(self.require()?.list(filter))
    }
    pub fn detail(&self, dataset: &str, source: &str, id: &str) -> Result<Value> {
        if !hex(dataset, 40) {
            return Err(Fault::invalid("invalid_dataset"));
        }
        let s = self.require()?;
        if dataset != s.dataset {
            return Err(Fault::missing("dataset_not_found"));
        }
        let mut row = s
            .workflows
            .into_iter()
            .find(|w| w["id"] == id && text(&w["source"]["repo"]) == source)
            .ok_or(Fault::missing("workflow_not_found"))?;
        row["dataset"] = dataset.into();
        row["source_commit"] = dataset.into();
        row["manifest_hash"] = s.hash.into();
        row["raw_fallback"] = row["projection_missing"].clone();
        Ok(row)
    }
    pub fn document(
        &self,
        dataset: &str,
        source: &str,
        workflow: &str,
        doc: &str,
        revision: i32,
        hash: &str,
    ) -> Result<Value> {
        let missing = || Fault::missing("document_not_found");
        let wf = self.detail(dataset, source, workflow)?;
        let docs = wf["documents"].as_object().ok_or_else(missing)?;
        let (map_key, d) = docs
            .iter()
            .find(|(k, d)| !doc.is_empty() && (k.as_str() == doc || d["id"] == doc))
            .ok_or_else(missing)?;
        let rev = d["revisions"]
            .as_array()
            .and_then(|arr| arr.iter().find(|r| r["revision"] == revision))
            .ok_or_else(missing)?;
        let expected = normalized(text(&rev["hash"]));
        if normalized(hash) != expected || expected.is_none() && !hash.is_empty() {
            return Err(missing());
        }
        if d["binary_reference"] == true {
            return Err(Fault::new("binary_reference", "media"));
        }
        let expected = expected.ok_or_else(missing)?;
        let raw = self
            .0
            .read(Entry::Blob(dataset, expected))?
            .ok_or(Fault::new("raw_content_missing", "missing_content"))?;
        let hash = digest(&raw);
        if &hash[7..] != expected {
            return Err(error("digest_mismatch"));
        }
        let id = d["id"].as_str().unwrap_or(map_key);
        let mut out = d.as_object().unwrap().clone();
        out.shift_remove("revisions");
        out.extend(rev.as_object().unwrap().clone());
        let content = std::str::from_utf8(&raw).ok();
        out.extend(json!({"dataset":dataset,"source_commit":dataset,"manifest_hash":wf["manifest_hash"],
            "source":source,"workflow":workflow,"id":id,"doc_id":id,"name":d["name"],"source_path":d["source_path"],
            "binary_reference":false,"revision":revision,"hash":hash,"byte_length":raw.len(),"is_utf8":content.is_some(),
            "content":content,"content_base64":STANDARD.encode(&raw)}).as_object().unwrap().clone());
        Ok(Value::Object(out))
    }
}

fn validate_documents(v: &Value) -> Result<usize> {
    if v.is_null() {
        return Ok(0);
    }
    let docs = v.as_object().ok_or_else(corrupt)?;
    for d in docs.values() {
        if !d.is_object() {
            return Err(corrupt());
        }
        if d["revisions"].is_null() {
            continue;
        }
        for rev in d["revisions"].as_array().ok_or_else(corrupt)? {
            let hash = text(&rev["hash"]);
            if rev["revision"]
                .as_i64()
                .and_then(|x| i32::try_from(x).ok())
                .is_none()
                || normalized(hash).is_none() && !(hash.is_empty() && d["binary_reference"] == true)
            {
                return Err(corrupt());
            }
        }
    }
    Ok(docs.len())
}

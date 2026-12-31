use super::{Result, Source};
use board_composition::source_archive::{Identity, Manifest, VersionInfo};
use board_wire::{canonical, digest};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const STORE: &str = "framework-workflows";
pub(super) const REPOSITORY: &str = "ai-collaboration-framework";
const NATIVE: &str = "native-workflow";
const HISTORY: &str = "archive-workflow";
const INDEX: &str = "archive-root-index";
const PAGE: usize = 100;
const MAX_UNITS: usize = 10_000;
const INVALID: &str = "invalid_catalog";

pub(super) fn string<'a>(record: &'a Value, key: &str) -> Result<&'a str> {
    record[key]
        .as_str()
        .filter(|x| !x.is_empty())
        .ok_or(INVALID)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Head {
    pub key: Identity,
    pub hash: String,
    pub original: String,
    pub kind: String,
}

fn source_id(kind: &str) -> Result<&'static str> {
    match kind {
        NATIVE => Ok("aicf-native"),
        HISTORY => Ok("aicf-archive"),
        INDEX => Ok("aicf-index"),
        _ => Err("unsupported_source_kind"),
    }
}

fn checksum(prefix: &str, s: &str) -> Result<String> {
    let hex = s.strip_prefix(prefix).ok_or(INVALID)?;
    if hex.len() != 64
        || !hex
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    {
        return Err(INVALID);
    }
    Ok(format!("sha256:{hex}"))
}

fn remote(kind: &str, original: &str) -> String {
    format!("unit-{}", &digest(format!("{kind}\0{original}"))[7..])
}

impl Head {
    fn selected(v: &Value) -> Result<Self> {
        let kind = string(v, "kind")?;
        let original = string(v, "workflow_id")?;
        let workflow = remote(kind, original);
        let version = string(v, "source_revision")?;
        if v["remote_workflow_id"] != workflow || (kind != NATIVE && v["snapshot_id"] != version) {
            return Err(INVALID);
        }
        let key = Identity {
            source: source_id(kind)?.into(),
            workflow,
            version: version.into(),
        };
        Ok(Self {
            key,
            hash: checksum("snapshot-", string(v, "snapshot_id")?)?,
            original: original.into(),
            kind: kind.into(),
        })
    }

    pub fn snapshot_id(&self) -> String {
        format!("snapshot-{}", &self.hash[7..])
    }

    pub fn read(&self, source: &mut impl Source) -> Result<Value> {
        let mut answer = source.read("source-read", json!({"snapshot_id":self.snapshot_id()}))?;
        if *self != Self::selected(&answer)? {
            return Err("source_changed");
        }
        let manifest = answer["manifest"].take();
        let checked = Manifest::verify(&manifest, &self.hash, &self.key.workflow)
            .map_err(|_| "invalid_manifest")?;
        let meta = &manifest["source"];
        let workflow = &manifest["workflow"];
        if meta["mapping_version"] != "source-store-mapping/1"
            || meta["kind"] != self.kind
            || meta["original_workflow_id"] != self.original
            || workflow["original_id"] != self.original
            || workflow["kind"] != self.kind
            || answer["title"] != workflow["title"]
            || answer["original_status"] != workflow["status"]
        {
            return Err("identity_mismatch");
        }
        if self.kind == NATIVE {
            let revision = checksum("native-", &self.key.version)?;
            let reference = workflow_ref(&self.original);
            let context = source.read("context", json!({"workflow_ref":reference}))?;
            if meta["native_revision"] != revision
                || context["revision"] != revision
                || context["workflow_ref"] != reference
                || !checked
                    .files
                    .iter()
                    .any(|f| f.path == "_native/state.json" && f.hash == revision)
            {
                return Err("revision_mismatch");
            }
        } else if meta["repository_id"] != REPOSITORY {
            return Err("repository_mismatch");
        }
        Ok(manifest)
    }
}

fn workflow_ref(id: &str) -> Value {
    json!({"provider_id":"local","store_id":STORE,"workflow_id":id})
}

fn pages(
    source: &mut impl Source,
    op: &str,
    mut visit: impl FnMut(&Value) -> Result<()>,
) -> Result<()> {
    let mut offset = 0;
    loop {
        let mut req = json!({"offset":offset,"limit":PAGE});
        if op == "find" {
            req["provider_id"] = "local".into()
        }
        let response = source.read(op, req)?;
        let items = response["items"].as_array().ok_or(INVALID)?;
        if items.len() > PAGE || offset + items.len() > MAX_UNITS {
            return Err("catalog_limit");
        }
        for item in items {
            visit(item)?;
        }
        offset += items.len();
        match response.get("next_offset") {
            Some(Value::Null) => return Ok(()),
            Some(n) if !items.is_empty() && n.as_u64() == Some(offset as u64) => {}
            _ => return Err("invalid_cursor"),
        }
    }
}

pub(super) fn select(source: &mut impl Source) -> Result<Vec<Head>> {
    let mut native = BTreeMap::new();
    pages(source, "find", |item| {
        let id = string(&item["workflow_ref"], "workflow_id")?;
        let revision = string(item, "revision")?.to_owned();
        if item["workflow_ref"] != workflow_ref(id)
            || native.insert(id.to_owned(), revision).is_some()
        {
            return Err(INVALID);
        }
        Ok(())
    })?;
    let mut units = BTreeMap::new();
    pages(source, "source-list", |item| {
        let head = Head::selected(item)?;
        if head.kind == NATIVE
            && native.remove(&head.original) != Some(checksum("native-", &head.key.version)?)
        {
            return Err("revision_mismatch");
        }
        if units.insert(head.key.workflow.clone(), head).is_some() {
            return Err("duplicate_unit");
        }
        Ok(())
    })?;
    if !native.is_empty() {
        return Err("missing_native_snapshot");
    }
    if units.is_empty() {
        return Err("empty_source");
    }
    Ok(units.into_values().collect())
}

/// Derive the same pin from source heads and an independently reopened workspace.
pub(super) fn fingerprint<'a>(values: impl Iterator<Item = (&'a Identity, &'a str)>) -> String {
    let records: BTreeSet<_> = values
        .map(|(k, h)| (&k.source, &k.workflow, &k.version, h))
        .collect();
    digest(canonical(&json!([
        "aicf-board/1",
        "local",
        STORE,
        REPOSITORY,
        records
    ])))
}

pub(super) fn preview(units: &[Head]) -> Value {
    let count = |kind: &str| units.iter().filter(|u| u.kind == kind).count();
    json!({"ok":true,"kind":"preview","units":units.len(),
        "native":count(NATIVE),"history":count(HISTORY),"indexes":count(INDEX),
        "fingerprint":fingerprint(units.iter().map(|u|(&u.key,u.hash.as_str())))})
}

pub(super) fn check_saved(entry: &VersionInfo, metadata: &Value) -> Result<()> {
    let source = &metadata["source"];
    let kind = string(source, "kind")?;
    let id = string(source, "original_workflow_id")?;
    if !entry.current
        || entry.revision != 1
        || source_id(kind)? != entry.identity.source
        || remote(kind, id) != entry.identity.workflow
        || metadata["workflow"]["original_id"] != id
        || source["mapping_version"] != "source-store-mapping/1"
        || (kind == NATIVE
            && source["native_revision"] != checksum("native-", &entry.identity.version)?)
        || (kind != NATIVE
            && (source["repository_id"] != REPOSITORY
                || checksum("snapshot-", &entry.identity.version)? != entry.hash))
    {
        return Err("invalid_replica");
    }
    Ok(())
}

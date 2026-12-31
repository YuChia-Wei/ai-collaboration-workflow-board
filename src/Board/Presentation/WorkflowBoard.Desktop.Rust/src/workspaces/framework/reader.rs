use super::{Path, Result, Session, Value, Workspace, catalog, json};
use board_composition::source_archive::{PAGE, PROFILE, VersionInfo};
use uuid::Uuid;

const INVALID: &str = "invalid_replica";

/// Verify without starting Python or requiring the original Framework checkout.
pub(crate) fn verify(path: &Path) -> Result<Value> {
    if !path.is_absolute()
        || !path.join(Session::SNAPSHOT).is_file()
        || !path.join("workflow-rust.lock").is_file()
    {
        return Err(INVALID);
    }
    let workspace = Workspace::open(path).map_err(|_| "workspace_unavailable")?;
    let products = workspace.products().map_err(|_| INVALID)?;
    let [only] = products.as_slice() else {
        return Err(INVALID);
    };
    if !workspace.is_read_only()
        || !workspace.unfinished().map_err(|_| INVALID)?.is_empty()
        || !workspace.pending().map_err(|_| INVALID)?.is_empty()
        || !workspace
            .snapshot(only.id)
            .map_err(|_| INVALID)?
            .workflows
            .is_empty()
    {
        return Err(INVALID);
    }
    let versions = workspace.versions(only.id).map_err(|_| INVALID)?;
    if versions.is_empty() {
        return Err(INVALID);
    }
    let fingerprint = catalog::fingerprint(versions.iter().map(|v| (&v.identity, v.hash.as_str())));
    let mut counts = Counts::default();
    for v in &versions {
        counts.read(&workspace, only.id, v)?;
    }
    let count = |source: &str| {
        versions
            .iter()
            .filter(|v| v.identity.source == source)
            .count()
    };
    Ok(
        json!({"ok":true,"kind":"replica","units":versions.len(),"fingerprint":fingerprint,
        "native":count("aicf-native"),"history":count("aicf-archive"),"indexes":count("aicf-index"),
        "files":counts.files,"bytes":counts.bytes,"tasks":counts.tasks,"results":counts.results,
        "incomplete_views":counts.incomplete,"issues":counts.issues}),
    )
}

#[derive(Default)]
struct Counts {
    files: u64,
    bytes: u64,
    tasks: usize,
    results: usize,
    incomplete: usize,
    issues: u64,
}
impl Counts {
    fn read(&mut self, work: &Workspace, product: Uuid, version: &VersionInfo) -> Result<()> {
        let key = &version.identity;
        let query = |name: &str, payload: Value| -> Result<Value> {
            let data = work
                .replica(
                    &json!({"service_contract_version":PROFILE,"schema_version":"1.0",
                "project_ref":{"store_id":"local","namespace":"personal","project_id":product},
                "query":name,"payload":payload}),
                )
                .map_err(|_| INVALID)?;
            if data["complete"] != true
                || data["manifest_hash"] != version.hash
                || data["revision"] != version.revision
                || data["source_id"] != key.source
                || data["workflow_id"] != key.workflow
                || data["source_revision"] != key.version
            {
                return Err(INVALID);
            }
            Ok(data)
        };
        let info = query("replica.read", key.payload())?;
        catalog::check_saved(version, &info["metadata"])?;
        self.files += info["file_count"].as_u64().ok_or(INVALID)?;
        self.bytes += info["total_bytes"].as_u64().ok_or(INVALID)?;
        let mut offset = 0usize;
        loop {
            // Each replica.board read reconstructs and verifies every file from its
            // stored chunks before projecting the requested subset of task cards.
            let mut payload = key.payload();
            payload["offset"] = offset.into();
            payload["limit"] = PAGE.into();
            let page = query("replica.board", payload)?;
            if page["offset"] != offset {
                return Err(INVALID);
            }
            if offset == 0 {
                self.incomplete += usize::from(page["projection_complete"] == false);
                self.issues += page["issue_count"].as_u64().ok_or(INVALID)?;
            }
            let tasks = page["tasks"].as_array().ok_or(INVALID)?;
            self.tasks += tasks.len();
            self.results += tasks
                .iter()
                .filter(|t| t["result_summary"].as_str().is_some_and(|s| !s.is_empty()))
                .count();
            offset += tasks.len();
            if page["has_more"] == false && page["total"] == offset {
                return Ok(());
            }
            if tasks.is_empty() || page["has_more"] != true {
                return Err(INVALID);
            }
        }
    }
}

use base64::{Engine, engine::general_purpose::STANDARD};
use board_composition::{fixed_catalog, source_archive::fixed::Filter};
use board_wire::digest;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn publish(root: &Path, id: &str, body: Value) -> PathBuf {
    let dir = root.join("datasets").join(id);
    fs::create_dir_all(dir.join("blobs")).unwrap();
    let raw = body.to_string();
    fs::write(dir.join("catalog.json"), &raw).unwrap();
    fs::write(
        root.join("active.json"),
        json!({"dataset":id,"manifest_hash":digest(raw)}).to_string(),
    )
    .unwrap();
    dir
}

#[test]
fn empty_is_distinguishable_from_unconfigured_missing_changed_and_corrupt() {
    let tmp = tempfile::tempdir().unwrap();
    let store = fixed_catalog(Some(tmp.path().into()));
    assert_eq!(
        fixed_catalog(None).status().unwrap()["state"],
        "unconfigured"
    );
    assert_eq!(store.status().unwrap()["reason"], "active_manifest_missing");
    assert_eq!(
        store.list(&Filter::default()).unwrap_err().error,
        "catalog_unavailable"
    );
    let id = "a".repeat(40);
    let dir = publish(tmp.path(), &id, json!({"source_commit":id,"workflows":{}}));
    assert_eq!(store.status().unwrap()["state"], "empty");
    assert_eq!(store.list(&Filter::default()).unwrap()["items"], json!([]));
    fs::write(dir.join("catalog.json"), "{}").unwrap();
    assert_eq!(store.status().unwrap_err().error, "digest_mismatch");
    let other = "b".repeat(40);
    publish(
        tmp.path(),
        &other,
        json!({"source_commit":id,"workflows":{}}),
    );
    assert_eq!(store.status().unwrap_err().error, "commit_mismatch");
    publish(
        tmp.path(),
        &other,
        json!({"source_commit":other,"document_count":10,"workflows":{"a":{"title":"new"}}}),
    );
    assert_eq!(store.status().unwrap()["raw_fallback"], true);
    assert_eq!(
        store.detail(&other, "", "a").unwrap()["projection_missing"],
        true
    );
    assert_eq!(
        store.detail(&id, "", "a").unwrap_err().error,
        "dataset_not_found"
    );
    assert_eq!(
        store.detail("../", "src", "a").unwrap_err().error,
        "invalid_dataset"
    );
}

#[test]
fn workflow_list_prefers_canonical_tasks_and_preserves_source_handoff_order() {
    let tmp = tempfile::tempdir().unwrap();
    let store = fixed_catalog(Some(tmp.path().into()));
    let id = "f".repeat(40);
    let mut wf = json!({"source":{"repo":"org","commit":id},"title":"排程","workflow_kind":"test",
        "work_items":[{"id":"t","path":"a"},{"id":"t","path":"tasks/x","status":"doing"},{"unresolved":true}],
        "documents":{"doc":{"name":"Plan","next_action":"read","source_path":"x"}},
        "steps":{"t":{"next_step":"act","status":"active","source_path":"tasks/x","source_document_id":"doc"}}
    });
    let mut entries = json!({"first":wf});
    wf["handoffs"] = json!([{},{"action":"start"}]);
    entries["second"] = wf;
    entries["third"] = json!({"status":"done","workflow_kind":"other"});
    publish(
        tmp.path(),
        &id,
        json!({"source_commit":id,"workflows":entries}),
    );
    let filter = Filter {
        q: "Plan".into(),
        status: "unrecorded".into(),
        kind: "test".into(),
        limit: Some(1),
        ..Default::default()
    };
    let page = store.list(&filter).unwrap();
    assert_eq!(page["catalog_total"], 3);
    assert_eq!(page["total"], 2);
    assert_eq!(page["has_more"], true);
    assert_eq!(page["facets"]["status"]["unrecorded"], 2);
    let first = &page["items"][0];
    assert!(first.get("documents").is_none());
    assert_eq!(first["work_item_count"], 1);
    assert_eq!(first["work_items"][0]["path"], "tasks/x");
    assert_eq!(
        first["next_action"],
        json!({"action":"act","source_path":"tasks/x","document_id":"doc"})
    );
    assert_eq!(
        store.detail(&id, "org", "second").unwrap()["next_action"]["action"],
        "start"
    );
    assert_eq!(
        store
            .list(&Filter {
                status: "source_completed".into(),
                limit: Some(101),
                ..Default::default()
            })
            .unwrap()["total"],
        1
    );
}

#[test]
fn original_bytes_are_selected_by_document_revision_and_digest_only() {
    let tmp = tempfile::tempdir().unwrap();
    let store = fixed_catalog(Some(tmp.path().into()));
    let id = "f".repeat(40);
    let body = [0, 255, 13, 10];
    let hash = digest(body);
    let docs = json!({"x":{"id":"x","source_path":"../../elsewhere","revisions":[{"revision":1,"hash":hash}]},
        "y":{"binary_reference":true,"revisions":[{"revision":1,"hash":hash}]}});
    let dir = publish(
        tmp.path(),
        &id,
        json!({"source_commit":id,"workflows":{"W":{"source":{"repo":"s"},"documents":docs}}}),
    );
    let read = |doc: &str, revision, hash: &str| store.document(&id, "s", "W", doc, revision, hash);
    assert_eq!(
        read("x", 1, &hash).unwrap_err().error,
        "raw_content_missing"
    );
    let blob = dir.join("blobs").join(&hash[7..]);
    fs::write(&blob, body).unwrap();
    assert_eq!(read("x", 2, &hash).unwrap_err().error, "document_not_found");
    assert_eq!(
        read("x", 1, &digest([])).unwrap_err().error,
        "document_not_found"
    );
    assert_eq!(read("y", 1, &hash).unwrap_err().error, "binary_reference");
    let result = read("x", 1, &hash[7..]).unwrap();
    assert_eq!(result["is_utf8"], false);
    assert!(result["content"].is_null());
    assert_eq!(result["content_base64"], STANDARD.encode(body));
    fs::write(&blob, "new").unwrap();
    assert_eq!(read("x", 1, &hash).unwrap_err().error, "digest_mismatch");
    #[cfg(unix)]
    {
        fs::remove_file(&blob).unwrap();
        let linked = tmp.path().join("elsewhere");
        fs::write(&linked, body).unwrap();
        std::os::unix::fs::symlink(linked, blob).unwrap();
        assert_eq!(
            read("x", 1, &hash).unwrap_err().error,
            "catalog_unavailable"
        );
    }
}

#[test]
fn fixed_catalog_matches_ordinal_titles_and_facets_without_equating_symbols_or_ligatures() {
    let tmp = tempfile::tempdir().unwrap();
    let store = fixed_catalog(Some(tmp.path().into()));
    let commit = "d".repeat(40);
    publish(
        tmp.path(),
        &commit,
        json!({"source_commit":commit,"workflows":{
            "first":{"title":"診間 Σ","workflow_kind":"π","owner_skill":"Å","source":{"repo":"MÉD"}},
            "second":{"title":"診間 K","workflow_kind":"π","owner_skill":"Å","source":{"repo":"MÉD"}},
            "third":{"title":"診間 K","workflow_kind":"π","owner_skill":"Å","source":{"repo":"MÉD"}}
        }}),
    );
    let search = |q: &str| {
        store
            .list(&Filter {
                q: q.into(),
                kind: "Π".into(),
                skill: "å".into(),
                source: "méd".into(),
                ..Default::default()
            })
            .unwrap()
    };
    assert_eq!(search("診間 ς")["items"][0]["id"], "first");
    let page = search("診間 k");
    assert_eq!(page["total"], 1);
    assert_eq!(page["items"][0]["id"], "second");
    assert_eq!(search("診間 K")["items"][0]["id"], "third");
}

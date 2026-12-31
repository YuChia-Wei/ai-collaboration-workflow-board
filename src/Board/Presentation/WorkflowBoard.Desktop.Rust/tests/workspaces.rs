//! Drive the packaged command and read back through the independent desktop entry.
use board_composition::collaboration::{PROFILE, reference};
use board_desktop::workspace::{Intent, Workspace};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use uuid::Uuid;

fn demo(path: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_wb-workspace"))
        .args(["demo", "--output"])
        .arg(path)
        .output()
        .unwrap()
}

#[test]
fn a_fresh_demo_can_be_continued_and_reinitializing_never_erases_the_first_run() {
    let base = tempfile::tempdir().unwrap();
    let path = base.path().join("可操作 範例");
    let created = demo(&path);
    assert!(created.status.success(), "{created:?}");
    let summary: Value = serde_json::from_slice(&created.stdout).unwrap();
    assert_eq!(summary["kind"], "demo");
    assert_eq!(summary["tasks"], 4);
    let work = Workspace::open(&path).unwrap();
    let id = work.products().unwrap()[0].id;
    let snapshot = work.snapshot(id).unwrap();
    assert_eq!(snapshot.plan.backlog.items.len(), 7);
    assert_eq!(snapshot.workflows.len(), 1);
    let flow = &snapshot.workflows[0];
    assert_eq!(flow["pbis"].as_array().unwrap().len(), 1);
    let name = flow["workflow_id"].as_str().unwrap();
    let revision = flow["revision"].as_i64().unwrap();
    let view = work.review(id, name, revision).unwrap();
    let tasks = view["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 4);
    for state in ["pending", "in_progress", "blocked", "completed"] {
        assert_eq!(
            tasks.iter().filter(|t| t["status"] == state).count(),
            1,
            "{view}"
        );
    }
    assert!(work.versions(id).unwrap().is_empty());
    assert!(work.pending().unwrap().is_empty());
    assert!(work.intents(id).unwrap().is_empty());
    let pending = tasks.iter().find(|t| t["status"] == "pending").unwrap();
    let command = Intent::Collaborate(json!({
        "service_contract_version":PROFILE, "schema_version":"2.0",
        "workflow_ref":reference(id, name), "operation_id":Uuid::new_v4(),
        "expected_revision":revision, "command":"task.claim",
        "payload":{"task_id":pending["id"],"expected_definition_revision":pending["definition_revision"],"session":null}
    }));
    let receipt = work.submit(&command).unwrap();
    assert_eq!(receipt["accepted"], true, "{receipt}");
    work.acknowledge(&command, &receipt).unwrap();
    drop(work);

    assert!(!demo(&path).status.success());
    let reopened = Workspace::open(&path).unwrap();
    let updated = reopened.review(id, name, revision + 1).unwrap();
    assert!(
        updated["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == pending["id"] && t["status"] == "in_progress")
    );
    let fresh = base.path().join("第二份");
    assert!(demo(&fresh).status.success());
    assert_ne!(
        Workspace::open(&fresh).unwrap().products().unwrap()[0].id,
        id
    );
}

#[test]
fn existing_directories_and_files_are_never_initialized_or_overwritten() {
    let base = tempfile::tempdir().unwrap();
    let file = base.path().join("mine");
    fs::write(&file, b"keep").unwrap();
    for path in [base.path(), file.as_path()] {
        let result = demo(path);
        assert!(!result.status.success());
        let error: Value = serde_json::from_slice(&result.stderr).unwrap();
        assert_eq!(error["error"], "output_exists");
    }
    assert_eq!(fs::read(file).unwrap(), b"keep");
    assert_eq!(fs::read_dir(base.path()).unwrap().count(), 1);
}

//! DT-04 exercises the actual process boundary, including SQLite's rollback journal.
use board_composition::{
    Operation,
    delivery::{self, Environment},
    product_registry::{Action, Change, Request},
};
use board_desktop::workspace::{Intent, Workspace};
use rusqlite::Connection;
use std::{
    env, fs,
    io::Read,
    path::Path,
    process::{Command, Stdio},
    time::Duration,
};
use uuid::Uuid;

const PRODUCT: Uuid = Uuid::from_u128(1);
fn intent() -> Intent {
    Intent::Deliver(Operation {
        product_id: PRODUCT,
        operation_id: Uuid::from_u128(2),
        expected_revision: 0,
        actor: "local-owner".into(),
        change: delivery::Change::Environment(Environment {
            environment_id: "qa".into(),
            name: "院方驗收".into(),
            purpose: "核對公告".into(),
            retired: false,
        }),
    })
}

fn child(root: &Path) {
    let workspace = Workspace::open(&root.join("space")).unwrap();
    let input = intent();
    let stage = env::var("BOARD_DT04_STAGE").unwrap();
    workspace.stage(&input).unwrap();
    if stage == "committed" {
        assert_eq!(workspace.submit(&input).unwrap()["accepted"], true);
    }
    fs::write(root.join("ready"), &stage).unwrap();
    if stage == "transaction" {
        workspace.submit(&input).expect("real delivery command");
        panic!("parent did not stop the in-flight transaction");
    }
    // The parent owns the pipe. A host exit releases the waiter even on test failure.
    let _ = std::io::stdin().read_exact(&mut [0; 1]);
}

mod cut;
use cut::Process;

fn interrupt(root: &Path, stage: &str) {
    let dir = root.join("space");
    let db = dir.join("desktop-rust.sqlite");
    let probe = Connection::open(&db).unwrap();
    probe.busy_timeout(Duration::ZERO).unwrap();
    if stage == "transaction" {
        // The adapter inserts the actual state before the receipt, within one transaction.
        probe
            .execute_batch(
                "CREATE TRIGGER hold_delivery BEFORE INSERT ON delivery_operations BEGIN
            SELECT max(x) FROM (WITH RECURSIVE hold(x) AS
            (VALUES(0) UNION ALL SELECT x+1 FROM hold WHERE x<100000000) SELECT x FROM hold);
            END;",
            )
            .unwrap();
    }
    let mut proc = Process(
        Command::new(env::current_exe().unwrap())
            .args([
                "--exact",
                "dt_04_interrupted_delivery_is_applied_once",
                "--nocapture",
            ])
            .env("BOARD_DT04_SCRATCH", root)
            .env("BOARD_DT04_STAGE", stage)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    proc.wait_for(
        &root.join("ready"),
        (stage == "transaction").then_some(&probe),
    );
    assert!(Workspace::open(&dir).is_err());
    if stage == "transaction" {
        let n: i64 = probe
            .query_row("SELECT count(*) FROM deliveries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
    }
    proc.terminate();
    if stage == "transaction" {
        probe.execute_batch("DROP TRIGGER hold_delivery").unwrap();
    }
}

#[test]
fn dt_04_interrupted_delivery_is_applied_once() {
    if let Some(path) = env::var_os("BOARD_DT04_SCRATCH") {
        return child(Path::new(&path));
    }
    for stage in ["intent", "transaction", "committed"] {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("space");
        let work = Workspace::open(&dir).unwrap();
        assert!(
            work.change(&Change {
                product_id: PRODUCT,
                action: Action::Create,
                request: Request {
                    operation_id: Uuid::new_v4(),
                    expected_revision: 0,
                    name: "門診".into()
                }
            })
            .unwrap()
            .accepted
        );
        drop(work);
        interrupt(root.path(), stage);
        let work = Workspace::open(&dir).unwrap();
        let input = intent();
        assert_eq!(work.intents(PRODUCT).unwrap(), std::slice::from_ref(&input));
        let original = work.lookup(&input).unwrap();
        let committed = stage == "committed";
        assert_eq!(original.is_some(), committed);
        let state = work.snapshot(PRODUCT).unwrap();
        assert_eq!(state.delivery.revision, i32::from(committed));
        assert_eq!(state.delivery.environments.len(), usize::from(committed));
        let receipt = work.submit(&input).unwrap();
        assert_eq!(receipt["accepted"], true);
        if let Some(original) = original {
            assert_eq!(original, receipt);
        }
        assert_eq!(work.submit(&input).unwrap(), receipt);
        work.acknowledge(&input, &receipt).unwrap();
        drop(work);
        let final_read = Workspace::open(&dir).unwrap();
        assert_eq!(final_read.lookup(&input).unwrap(), Some(receipt));
        assert!(final_read.intents(PRODUCT).unwrap().is_empty());
        let state = final_read.snapshot(PRODUCT).unwrap();
        assert_eq!(state.delivery.revision, 1);
        assert_eq!(state.delivery.environments.len(), 1);
        assert_eq!(state.delivery.environments[0].name, "院方驗收");
        assert_eq!(state.product.revision, 1);
        assert_eq!(state.plan.backlog.revision, 0);
    }
}

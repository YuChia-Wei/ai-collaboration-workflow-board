//! DT-10 controller for the disposable filesystem created by quota-linux.mjs.
#[path = "../tests/support/version_two.rs"]
mod old;

use board_composition::{OpenError, desktop::Session};
use board_desktop::workspace::{Error, Workspace};
use rusqlite::ErrorCode;
use std::{env, fs, path::Path};

fn main() {
    let phase = env::args().nth(1).expect("Run quota-linux.mjs");
    assert!(cfg!(target_os = "linux") && env::var("BOARD_QUOTA_TEST").as_deref() == Ok("tmpfs"));
    let root = Path::new("/quota/work");
    let case = serde_json::from_str(old::SCENARIO).unwrap();
    let fresh = Path::new("/quota/new");
    match phase.as_str() {
        "init-full" => {
            let error = Session::open(fresh)
                .err()
                .expect("a new board requires space");
            assert!(error.is_storage_full(), "{error:?}");
        }
        "init" => {
            let work = Workspace::open(fresh).unwrap();
            assert!(work.products().unwrap().is_empty());
            assert!(work.pending().unwrap().is_empty());
        }
        "prepare" => {
            fs::create_dir(root).unwrap();
            old::old_workspace(root, &case)
        }
        "preflight" => {
            let error = Session::open(root)
                .err()
                .expect("no space for the rollback journal");
            assert!(
                matches!(error, OpenError::File(_)) && error.is_storage_full(),
                "{error:?}"
            );
        }
        "upgrade-full" => {
            let error = Session::open(root)
                .err()
                .expect("the upgrade should need more pages");
            assert!(
                matches!(error, OpenError::Database(ref err)
                    if err.sqlite_error_code() == Some(ErrorCode::DiskFull)),
                "{error:?}"
            );
        }
        "upgrade" => {
            let work = Workspace::open(root).unwrap();
            assert_eq!(work.pending().unwrap().len(), 3);
        }
        "ack-full" => {
            let work = Workspace::open(root).unwrap();
            let pending = work.pending().unwrap();
            assert_eq!(pending.len(), 3);
            for op in &pending[..2] {
                let before = work
                    .receipt(op.product_id, op.request.operation_id)
                    .unwrap()
                    .unwrap();
                let error = work.check(op).unwrap_err();
                assert!(
                    matches!(error, Error::Local(OpenError::Database(ref err))
                        if err.sqlite_error_code() == Some(ErrorCode::DiskFull)),
                    "{error:?}"
                );
                assert!(error.to_string().contains("空間不足"), "{error}");
                let after = work
                    .receipt(op.product_id, op.request.operation_id)
                    .unwrap()
                    .unwrap();
                assert_eq!(before, after);
            }
            assert_eq!(work.check(&pending[2]).unwrap(), None);
            let error = work.change(&pending[2]).unwrap_err();
            assert!(error.to_string().contains("空間不足"), "{error:?}");
            assert_eq!(work.check(&pending[2]).unwrap(), None);
            assert_eq!(work.pending().unwrap(), pending);
            assert_eq!(
                work.product(pending[2].product_id).unwrap().revision,
                case["expected"]["race"]["revision"].as_i64().unwrap() as i32
            );
        }
        "recover" => old::recover(root, &case),
        _ => panic!("Run quota-linux.mjs"),
    }
    println!("PASS desktop {phase}");
}

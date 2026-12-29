pub mod files;
mod intent;
mod participant;
pub use participant::Participant;
mod sample;
use board_composition::product_backlog::{Operation, Plan, Receipt as PlanReceipt};
use board_composition::{
    OpenError,
    desktop::Session,
    product_registry::{Change, Error as RegistryError, Product, Receipt},
};
pub use files::Transfer;
pub use intent::{Intent, RecordSet};
use std::path::Path;
use uuid::Uuid;

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("{}", registry_message(.0))]
    Registry(#[from] RegistryError),
    #[error("{}", local_message(.0))]
    Local(#[from] OpenError),
    #[error("無法讀取或建立檔案 · {0}")]
    File(#[from] std::io::Error),
    #[error(transparent)]
    Protocol(#[from] board_wire::Fault),
    #[error("無法核對操作內容，已保留原始資料。")]
    Mismatch,
    #[error("無法驗證受託身分。請核對工作區、系統授權、憑證及到期時間。")]
    Access,
}

const FULL: &str = "工作區儲存空間不足。請保留資料檔並騰出空間，先核對待確認操作，查無回條再重送。";

fn registry_message(error: &RegistryError) -> String {
    match error {
        RegistryError::StorageFull => FULL.into(),
        RegistryError::Storage => "無法讀寫工作區，請保留原始資料並核對待確認操作。".into(),
        RegistryError::Busy => "工作區忙碌，請稍後再試。".into(),
        _ => error.to_string(),
    }
}

fn local_message(error: &OpenError) -> String {
    if error.is_storage_full() {
        FULL.into()
    } else {
        error.to_string()
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Default, Copy, Clone)]
pub struct Unconfirmed {
    pub planning: usize,
    pub work: usize,
}
impl Unconfirmed {
    pub fn count(self) -> usize {
        self.planning + self.work
    }
}
pub struct Workspace {
    session: Session,
}

fn scope(change: &Change) -> String {
    format!("local-owner/registry/v1/{}", change.product_id)
}

impl Workspace {
    pub fn open(dir: &Path) -> Result<Self> {
        Ok(Self {
            session: Session::open(dir)?,
        })
    }

    pub fn product(&self, id: Uuid) -> Result<Product> {
        Ok(self.session.board().registry().get(id)?)
    }

    pub fn plan(&self, id: Uuid) -> Result<Plan> {
        Ok(self.session.board().backlog().get(id)?)
    }
    pub fn planning_pending(&self, id: Uuid) -> Result<Vec<Operation>> {
        let scope = format!("local-owner/planning/v1/{id}");
        self.session
            .pending_in(&scope)?
            .into_iter()
            .filter(|(key, _, _)| *key == scope)
            .map(|(_, op, payload)| {
                let change: Operation =
                    serde_json::from_str(&payload).map_err(|_| Error::Mismatch)?;
                if change.product_id != id
                    || change.operation_id.to_string() != op
                    || change.actor != "local-owner"
                {
                    return Err(Error::Mismatch);
                }
                Ok(change)
            })
            .collect()
    }
    pub fn submit_plan(&self, op: &Operation) -> Result<PlanReceipt> {
        op.validate()?;
        if op.actor != "local-owner" {
            return Err(Error::Mismatch);
        }
        let scope = format!("local-owner/planning/v1/{}", op.product_id);
        if !self.session.remember(
            &scope,
            &op.operation_id.to_string(),
            &serde_json::to_string(op).map_err(|_| Error::Mismatch)?,
        )? {
            return Err(RegistryError::PayloadConflict.into());
        }
        let result = self.session.board().plan(op);
        if matches!(result, Err(RegistryError::PayloadConflict)) {
            self.session.forget(
                &scope,
                &op.operation_id.to_string(),
                &serde_json::to_string(op).map_err(|_| Error::Mismatch)?,
            )?;
        }
        Ok(result?)
    }
    pub fn check_plan(&self, op: &Operation) -> Result<Option<PlanReceipt>> {
        Ok(self.session.board().backlog().matching_receipt(op)?)
    }
    pub fn confirm_plan(&self, op: &Operation, received: &PlanReceipt) -> Result<()> {
        if op.actor != "local-owner" {
            return Err(Error::Mismatch);
        }
        Ok(self.session.confirm_plan(
            &format!("local-owner/planning/v1/{}", op.product_id),
            op,
            received,
        )?)
    }
    pub fn products(&self) -> Result<Vec<Product>> {
        let registry = self.session.board().registry();
        let mut products = vec![];
        let mut cursor = None;
        loop {
            let page = registry.list(100, cursor)?;
            products.extend(page.items);
            cursor = page.next_cursor;
            if cursor.is_none() {
                return Ok(products);
            }
        }
    }

    pub fn receipt(&self, id: Uuid, op: Uuid) -> Result<Option<Receipt>> {
        Ok(self.session.board().registry().receipt(id, op)?)
    }

    pub fn pending(&self) -> Result<Vec<Change>> {
        self.session
            .pending_in("local-owner/registry/v1/")?
            .into_iter()
            .filter(|(key, _, _)| key.starts_with("local-owner/registry/v1/"))
            .map(|(key, op, json)| {
                let change: Change = serde_json::from_str(&json).map_err(|_| Error::Mismatch)?;
                if scope(&change) != key || change.request.operation_id.to_string() != op {
                    return Err(Error::Mismatch);
                }
                change.validate()?;
                Ok(change)
            })
            .collect()
    }

    fn prepare(&self, change: &Change) -> Result<()> {
        change.validate()?;
        if !self.session.remember(
            &scope(change),
            &change.request.operation_id.to_string(),
            &serde_json::to_string(change).map_err(|_| Error::Mismatch)?,
        )? {
            return Err(RegistryError::PayloadConflict.into());
        }
        Ok(())
    }

    pub(crate) fn confirm(&self, change: &Change, receipt: &Receipt) -> Result<()> {
        Ok(self
            .session
            .confirm_registry(&scope(change), change, receipt)?)
    }

    fn discard_conflict(&self, change: &Change) -> Result<()> {
        Ok(self.session.forget(
            &scope(change),
            &change.request.operation_id.to_string(),
            &serde_json::to_string(change).map_err(|_| Error::Mismatch)?,
        )?)
    }

    pub fn change(&self, change: &Change) -> Result<Receipt> {
        let receipt = self.commit(change)?;
        self.confirm(change, &receipt)?;
        Ok(receipt)
    }
    pub(crate) fn commit(&self, change: &Change) -> Result<Receipt> {
        self.prepare(change)?;
        let result = self.session.board().registry().change(change);
        match &result {
            Ok(receipt)
                if receipt.product_id == change.product_id
                    && receipt.operation_id == change.request.operation_id => {}
            Err(RegistryError::PayloadConflict) => self.discard_conflict(change)?,
            Ok(_) => return Err(Error::Mismatch),
            Err(_) => {}
        }
        Ok(result?)
    }

    pub(crate) fn lookup_change(&self, change: &Change) -> Result<Option<Receipt>> {
        Ok(self.session.board().registry().matching_receipt(change)?)
    }

    /// Query first. A missing receipt never implicitly starts a write.
    pub fn check(&self, change: &Change) -> Result<Option<Receipt>> {
        let result = self.lookup_change(change)?;
        if let Some(receipt) = &result {
            self.confirm(change, receipt)?;
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use board_composition::product_registry::{Action, Product};
    use serde_json::{Value, json};
    use std::{process::Command, sync::Barrier, thread};

    fn given_history() -> Value {
        serde_json::from_str(include_str!(
            "../../../../Tests/Conformance/ProductRegistry/rename-recovery.json"
        ))
        .unwrap()
    }

    fn command(product_id: Uuid, action: Action, input: &Value) -> Change {
        Change {
            product_id,
            action,
            request: serde_json::from_value(input.clone()).unwrap(),
        }
    }

    fn then_catalog(work: &Workspace, ids: &[Uuid], target: Uuid, state: &Value, original: &Value) {
        let products = work.products().unwrap();
        assert_eq!(products.len(), ids.len());
        for id in ids {
            let mut expected = if *id == target {
                state.clone()
            } else {
                original.clone()
            };
            expected["id"] = json!(id);
            assert!(products.contains(&serde_json::from_value::<Product>(expected).unwrap()));
        }
    }

    #[test]
    fn pr_01_to_03_recover_the_committed_but_unconfirmed_rename() {
        let dir = tempfile::tempdir().unwrap();
        let work = Workspace::open(dir.path()).unwrap();
        let h = given_history();
        let expected = &h["expected"];
        let target = serde_json::from_value(h["target"].clone()).unwrap();
        let mut ids = vec![target];
        ids.extend(serde_json::from_value::<Vec<Uuid>>(h["peers"].clone()).unwrap());
        assert_eq!(ids.len(), 3);
        let mut decisions = vec![];
        for &id in &ids {
            let create = command(id, Action::Create, &h["create"]);
            assert!(
                work.receipt(id, create.request.operation_id)
                    .unwrap()
                    .is_none()
            );
            let r = work.change(&create).unwrap();
            assert_eq!(
                json!(r),
                json!({"productId":id,"operationId":create.request.operation_id,"accepted":true,
                "product":{"id":id,"name":expected["created"]["name"],"revision":expected["created"]["revision"]},
                "revision":expected["created"]["revision"],"error":null})
            );
            assert_eq!(work.change(&create).unwrap(), r);
            let mut new = create.clone();
            new.request.name = h["changedName"].as_str().unwrap().into();
            assert_eq!(
                work.change(&new).unwrap_err().to_string(),
                expected["payloadConflict"]
            );
            decisions.push((create, r));
        }
        then_catalog(
            &work,
            &ids,
            target,
            &expected["created"],
            &expected["created"],
        );
        let race = |i| command(target, Action::Rename, &h["race"][i]);
        let gate = Barrier::new(2);
        let send = |i: usize| {
            let change = race(i);
            gate.wait();
            let r = work.change(&change).unwrap();
            (change, r)
        };
        let both = thread::scope(|s| {
            let a = s.spawn(|| send(0));
            let b = s.spawn(|| send(1));
            [a.join().unwrap(), b.join().unwrap()]
        });
        assert_ne!(both[0].1.accepted, both[1].1.accepted);
        for (change, r) in both {
            assert_eq!(
                (r.product_id, r.operation_id),
                (target, change.request.operation_id)
            );
            assert_eq!(
                r.revision,
                expected["race"]["revision"].as_i64().unwrap() as i32
            );
            if r.accepted {
                let name = &change.request.name;
                let state = json!({"name":name,"revision":r.revision});
                assert_eq!(
                    json!(r.product),
                    json!({"id":target,"name":name,"revision":r.revision})
                );
                assert!(r.error.is_none());
                then_catalog(&work, &ids, target, &state, &expected["created"]);
            } else {
                assert_eq!(json!(r.error), expected["race"]["conflict"]);
                assert!(r.product.is_none());
            }
            decisions.push((change, r));
        }
        let lost = command(target, Action::Rename, &h["unconfirmed"]);
        work.prepare(&lost).unwrap();
        work.session.board().registry().change(&lost).unwrap();
        drop(work);
        let work = Workspace::open(dir.path()).unwrap();
        assert_eq!(work.pending().unwrap(), std::slice::from_ref(&lost));
        let result = work.check(&lost).unwrap().unwrap();
        assert_eq!(
            json!(result),
            json!({"productId":target,"operationId":lost.request.operation_id,"accepted":true,
            "product":{"id":target,"name":expected["recovered"]["name"],"revision":expected["recovered"]["revision"]},
            "revision":expected["recovered"]["revision"],"error":null})
        );
        decisions.push((lost, result));
        for (change, original) in decisions {
            assert_eq!(
                work.receipt(change.product_id, change.request.operation_id)
                    .unwrap()
                    .as_ref(),
                Some(&original)
            );
            assert_eq!(work.change(&change).unwrap(), original);
            then_catalog(
                &work,
                &ids,
                target,
                &expected["recovered"],
                &expected["created"],
            );
        }
        assert!(work.pending().unwrap().is_empty());
    }

    #[test]
    fn unsubmitted_intent_needs_explicit_replay() {
        let dir = tempfile::tempdir().unwrap();
        let change = command(Uuid::new_v4(), Action::Create, &given_history()["create"]);
        Workspace::open(dir.path())
            .unwrap()
            .prepare(&change)
            .unwrap();
        let work = Workspace::open(dir.path()).unwrap();
        assert_eq!(work.check(&change).unwrap(), None);
        assert!(work.products().unwrap().is_empty());
        let mut replaced = change.clone();
        replaced.request.name = "另一個請求".into();
        assert!(work.change(&replaced).is_err());
        assert_eq!(work.pending().unwrap(), std::slice::from_ref(&change));
        assert!(work.change(&change).unwrap().accepted);
        assert!(work.pending().unwrap().is_empty());
    }

    #[test]
    fn workspace_lock_is_exclusive_across_processes() {
        const KEY: &str = "BOARD_CHILD_TEST_WORKSPACE";
        if let Some(path) = std::env::var_os(KEY) {
            assert!(matches!(
                Workspace::open(Path::new(&path)),
                Err(Error::Local(OpenError::Busy))
            ));
            println!("exclusive lock verified");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let work = Workspace::open(dir.path()).unwrap();
        let child = Command::new(std::env::current_exe().unwrap())
            .args([
                "workspace_lock_is_exclusive_across_processes",
                "--nocapture",
            ])
            .env(KEY, dir.path())
            .output()
            .unwrap();
        assert!(
            child.status.success()
                && String::from_utf8_lossy(&child.stdout).contains("exclusive lock verified")
        );
        drop(work);
        assert!(Workspace::open(dir.path()).is_ok());
    }
}

#[cfg(test)]
mod planning_tests {
    use super::*;
    use board_composition::{
        product_backlog::{self as backlog, Operation},
        product_registry::{Action, Request},
    };

    fn given_product(work: &Workspace) -> Uuid {
        let id = Uuid::new_v4();
        work.change(&Change {
            action: Action::Create,
            product_id: id,
            request: Request {
                operation_id: Uuid::new_v4(),
                expected_revision: 0,
                name: "預約".into(),
            },
        })
        .unwrap();
        id
    }

    #[test]
    fn planning_and_rename_keep_independent_history_and_recover_in_the_right_product() {
        let dir = tempfile::tempdir().unwrap();
        let work = Workspace::open(dir.path()).unwrap();
        let id = given_product(&work);
        let other = given_product(&work);
        let rename = Change {
            action: Action::Rename,
            product_id: id,
            request: Request {
                operation_id: Uuid::new_v4(),
                expected_revision: 1,
                name: "門診".into(),
            },
        };
        let op = Operation {
            product_id: id,
            operation_id: rename.request.operation_id,
            actor: "local-owner".into(),
            request: backlog::Request {
                expected_revision: 0,
                change: backlog::Change::Create(backlog::Create {
                    kind: "Epic".into(),
                    item_id: Uuid::new_v4(),
                    title: "新時段".into(),
                    ..Default::default()
                }),
            },
        };
        let receipt = work.submit_plan(&op).unwrap();
        assert!(receipt.accepted);
        let calendar = Operation {
            operation_id: Uuid::new_v4(),
            request: backlog::Request {
                expected_revision: 0,
                change: backlog::Change::CreateSprint(backlog::Schedule {
                    sprint_id: Uuid::new_v4(),
                    name: "第一期".into(),
                    start_date: "2027-01-04".parse().unwrap(),
                    duration_weeks: None,
                    start_weekday: None,
                    save_as_default: false,
                    following: vec![],
                }),
            },
            ..op.clone()
        };
        let scheduled = work.submit_plan(&calendar).unwrap();
        assert!(scheduled.accepted);
        work.confirm_plan(&calendar, &scheduled).unwrap();
        let before = work.plan(id).unwrap();
        assert_eq!(work.change(&rename).unwrap().revision, 2);
        drop(work);
        let work = Workspace::open(dir.path()).unwrap();
        assert_eq!(work.plan(id).unwrap(), before);
        assert_eq!(work.plan(other).unwrap(), Plan::default());
        assert!(work.planning_pending(other).unwrap().is_empty());
        assert_eq!(
            work.planning_pending(id).unwrap(),
            std::slice::from_ref(&op)
        );
        assert_eq!(work.check_plan(&op).unwrap().as_ref(), Some(&receipt));
        work.confirm_plan(&op, &receipt).unwrap();
        assert!(work.planning_pending(id).unwrap().is_empty());
    }
}

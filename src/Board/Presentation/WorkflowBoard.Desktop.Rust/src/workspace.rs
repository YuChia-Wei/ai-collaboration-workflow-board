use board_composition::{
    OpenError,
    desktop::Session,
    product_registry::{Change, Error as RegistryError, Product, Receipt},
};
use std::path::Path;
use uuid::Uuid;

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error(transparent)]
    Registry(#[from] RegistryError),
    #[error(transparent)]
    Local(#[from] OpenError),
    #[error("無法核對操作內容，已保留原始資料。")]
    Mismatch,
}

pub type Result<T> = std::result::Result<T, Error>;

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
            .pending()?
            .into_iter()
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

    pub(crate) fn confirm(&self, change: &Change) -> Result<()> {
        Ok(self.session.forget(
            &scope(change),
            &change.request.operation_id.to_string(),
            &serde_json::to_string(change).map_err(|_| Error::Mismatch)?,
        )?)
    }

    pub fn change(&self, change: &Change) -> Result<Receipt> {
        let receipt = self.commit(change)?;
        self.confirm(change)?;
        Ok(receipt)
    }
    pub(crate) fn commit(&self, change: &Change) -> Result<Receipt> {
        self.prepare(change)?;
        let result = self.session.board().registry().change(change);
        match &result {
            Ok(receipt)
                if receipt.product_id == change.product_id
                    && receipt.operation_id == change.request.operation_id => {}
            Err(RegistryError::PayloadConflict) => self.confirm(change)?,
            Ok(_) => return Err(Error::Mismatch),
            Err(_) => {}
        }
        Ok(result?)
    }

    /// Query first. A missing receipt never implicitly starts a write.
    pub fn check(&self, change: &Change) -> Result<Option<Receipt>> {
        let result = self.session.board().registry().matching_receipt(change)?;
        if result.is_some() {
            self.confirm(change)?;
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

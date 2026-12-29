use super::{Action, Product, Rejection, domain};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub operation_id: Uuid,
    pub expected_revision: i32,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub product_id: Uuid,
    pub action: Action,
    pub request: Request,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub product_id: Uuid,
    pub operation_id: Uuid,
    pub accepted: bool,
    pub revision: i32,
    pub product: Option<Product>,
    pub error: Option<Rejection>,
}

/// A receipt is historical. Validate it against the stored command, never
/// against a product which another operation may already have renamed.
impl Receipt {
    pub fn matches(&self, change: &Change) -> bool {
        if self.product_id != change.product_id
            || self.operation_id != change.request.operation_id
            || self.revision < i32::from(self.accepted)
        {
            return false;
        }
        let Ok(name) = change.validate() else {
            return false;
        };
        let before = self.revision - i32::from(self.accepted);
        let target = domain::check_target(
            change.action,
            (before > 0).then_some(before),
            i64::from(change.request.expected_revision),
        );
        match (&self.product, self.accepted, self.error) {
            (Some(product), true, None) => {
                target.is_ok()
                    && product.id == self.product_id
                    && product.revision == self.revision
                    && product.name == name
            }
            (None, false, Some(error)) => {
                let result = target.and_then(domain::advance);
                result == Err(error)
            }
            _ => false,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub items: Vec<Product>,
    pub next_cursor: Option<Uuid>,
}

pub use crate::{Error, Result};

/// Serialize the decision with the current snapshot and persist it atomically.
/// Return a prior matching decision before invoking the callback.
pub trait Store {
    fn transact(
        &self,
        change: &Change,
        decide: impl FnOnce(Option<&Product>) -> Receipt,
    ) -> Result<Receipt>;
    fn get(&self, id: Uuid) -> Result<Option<Product>>;
    fn receipt(&self, id: Uuid, operation: Uuid) -> Result<Option<Receipt>>;
    fn matching_receipt(&self, change: &Change) -> Result<Option<Receipt>>;
    /// One committed view of the local directory, without minting page tokens.
    fn directory(&self) -> Result<Vec<Product>>;
    fn list(&self, limit: u32, cursor: Option<Uuid>) -> Result<Page>;
}

impl Change {
    pub fn validate(&self) -> Result<&str> {
        if self.product_id.is_nil()
            || self.request.operation_id.is_nil()
            || self.request.expected_revision < 0
        {
            return Err(Error::Invalid(
                "請提供產品識別碼、操作識別碼及有效的預期修訂。",
            ));
        }
        domain::valid_name(&self.request.name)
            .ok_or(Error::Invalid("產品名稱須為 1 至 160 個字元。"))
    }
}

pub struct Registry<S>(pub S);
impl<S: Store> Registry<S> {
    pub fn get(&self, id: Uuid) -> Result<Product> {
        self.0.get(id)?.ok_or(Error::NotFound)
    }
    pub fn receipt(&self, id: Uuid, op: Uuid) -> Result<Option<Receipt>> {
        self.0.receipt(id, op)
    }
    pub fn matching_receipt(&self, change: &Change) -> Result<Option<Receipt>> {
        self.0.matching_receipt(change)
    }
    pub fn directory(&self) -> Result<Vec<Product>> {
        self.0.directory()
    }
    pub fn list(&self, limit: u32, cursor: Option<Uuid>) -> Result<Page> {
        if !(1..=100).contains(&limit) {
            return Err(Error::Invalid("每頁筆數須介於 1 與 100。"));
        }
        self.0.list(limit, cursor)
    }

    pub fn change(&self, change: &Change) -> Result<Receipt> {
        let name = change.validate()?;
        self.0.transact(change, |current| {
            let decision = domain::decide(
                change.product_id,
                current,
                change.action,
                i64::from(change.request.expected_revision),
                name,
            );
            let revision = match &decision {
                Ok(p) => p.revision,
                Err(_) => current.map_or(0, |p| p.revision),
            };
            Receipt {
                product_id: change.product_id,
                operation_id: change.request.operation_id,
                revision,
                accepted: decision.is_ok(),
                error: decision.as_ref().err().copied(),
                product: decision.ok(),
            }
        })
    }
}

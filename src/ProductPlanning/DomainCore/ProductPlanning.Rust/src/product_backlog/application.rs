use super::{Change, Fault, Plan};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub expected_revision: i32,
    #[serde(flatten)]
    pub change: Change,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Operation {
    pub product_id: Uuid,
    pub operation_id: Uuid,
    pub actor: String,
    pub request: Request,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub product_id: Uuid,
    pub operation_id: Uuid,
    pub accepted: bool,
    pub revision: i32,
    pub status: u16,
    pub error: Option<String>,
}

pub trait Store {
    fn get(&self, product: Uuid) -> Result<Plan>;
    fn receipt(&self, product: Uuid, operation: Uuid) -> Result<Option<Receipt>>;
    fn matching_receipt(&self, op: &Operation) -> Result<Option<Receipt>>;
    fn execute(
        &self,
        op: &Operation,
        decide: impl FnOnce(Plan) -> (Receipt, Option<Plan>),
    ) -> Result<Receipt>;
}

impl Operation {
    pub fn validate(&self) -> Result<()> {
        if self.product_id.is_nil()
            || self.operation_id.is_nil()
            || self.actor.trim().is_empty()
            || !(0..i32::MAX).contains(&self.request.expected_revision)
        {
            return Err(Error::Invalid(
                "請提供有效產品、操作識別、操作者與預期修訂。",
            ));
        }
        Ok(())
    }
    pub fn decide(&self, current: Plan, at: &str) -> (Receipt, Option<Plan>) {
        let change = &self.request.change;
        let mut receipt = Receipt {
            product_id: self.product_id,
            operation_id: self.operation_id,
            accepted: false,
            revision: current.revision_for(change),
            status: 200,
            error: None,
        };
        match current.apply(change, self.request.expected_revision, at, &self.actor) {
            Ok(next) => {
                receipt.revision = next.revision_for(change);
                receipt.accepted = true;
                (receipt, Some(next))
            }
            Err(fault) => {
                let (code, msg) = match fault {
                    Fault::Invalid(e) => (400, e),
                    Fault::Conflict(e) => (409, e),
                    Fault::Missing(e) => (404, e),
                };
                receipt.status = code;
                receipt.error = Some(msg.into());
                (receipt, None)
            }
        }
    }
}
pub struct Planning<S>(pub S);
impl<S: Store> Planning<S> {
    pub fn get(&self, product: Uuid) -> Result<Plan> {
        self.0.get(product)
    }
    pub fn receipt(&self, product: Uuid, operation: Uuid) -> Result<Option<Receipt>> {
        self.0.receipt(product, operation)
    }
    pub fn matching_receipt(&self, op: &Operation) -> Result<Option<Receipt>> {
        self.0.matching_receipt(op)
    }
    pub fn execute(&self, op: &Operation, at: &str) -> Result<Receipt> {
        op.validate()?;
        self.0.execute(op, |plan| op.decide(plan, at))
    }
}

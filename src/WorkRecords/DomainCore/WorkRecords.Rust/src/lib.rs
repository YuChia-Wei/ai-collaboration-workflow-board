//! Independent personal and portable workflow records.
#[macro_use]
mod data;
use Record as Value;
pub use data::Record;
mod application;
mod human;
mod local;
pub use local::document_review;
pub mod portable;
pub use application::{Change, Command, Listing, Page, Search, context, summary};
use board_wire::{Fault, Result, digest};
use serde_json::json;
use uuid::Uuid;

pub const HUMAN: &str = "framework-board/1";
pub fn hex(bytes: impl AsRef<[u8]>) -> String {
    digest(bytes)[7..].to_owned()
}
/// The portable format uses Unicode scalar order, unlike the collaboration protocol.
pub fn hash(body: &Value) -> String {
    let mut sorted = body.clone();
    sorted.sort_all_objects();
    hex(sorted.to_string())
}
#[derive(Clone, Debug)]
pub struct Access {
    pub product: Uuid,
    pub human: bool,
    pub namespace: String,
    pub principal: String,
    pub roles: Vec<String>,
}
impl Access {
    pub fn personal(product: Uuid) -> Self {
        Self {
            product,
            human: true,
            namespace: "personal".into(),
            principal: "local-owner".into(),
            roles: vec!["read".into(), "write".into()],
        }
    }
    pub fn require(&self, role: &str) -> Result<()> {
        if !self.roles.iter().any(|r| r == role) {
            return Err(Fault::forbidden("forbidden"));
        }
        Ok(())
    }
    pub fn scope(&self) -> String {
        let scope = if self.human {
            &self.principal
        } else {
            &self.namespace
        };
        json!([
            self.product,
            if self.human { "human" } else { "local" },
            scope
        ])
        .to_string()
    }
}

//! The Windows desktop and the AI CLI use this same live connector. It never
//! owns a Board database, starts a web host, or imports a local work replica.
mod azure;
mod discussion;
pub use discussion::{Card, Comment, CommentPage};
mod mock;
mod movement;
pub use movement::{Move, accepts, siblings};
mod profile;
mod service;
#[cfg(windows)]
mod windows;

pub use azure::DirectoryEntry;
pub use external_sources::source_observation::sprints::{
    Fields, Item, Parent, Selection, Template, TemplateTask, WorkItemFilter, identity, normalize,
    templates,
};
pub use profile::{Connection, DEFAULT_TEMPLATES, Mode, Profile, Settings};
use serde::Serialize;
pub use service::{Client, Draft, Outcome, Plan, PlannedTask, Status};
use sha2::{Digest, Sha256};

pub type Result<T> = std::result::Result<T, Fault>;

#[derive(Debug, Clone, Serialize)]
pub struct Fault {
    pub error: &'static str,
    pub uncertain: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub http: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub win32: Option<u32>,
}

impl From<&'static str> for Fault {
    fn from(error: &'static str) -> Self {
        Self {
            error,
            uncertain: false,
            http: None,
            win32: None,
        }
    }
}
impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(n) = self.http {
            write!(f, "HTTP {n} · ")?;
        }
        if let Some(n) = self.win32 {
            write!(f, "Windows {n} · ")?;
        }
        write!(f, "{}", self.error)
    }
}
impl std::error::Error for Fault {}
impl From<std::io::Error> for Fault {
    fn from(_: std::io::Error) -> Self {
        "無法存取本機 Sprint 資料，請檢查資料夾、權限及剩餘空間。".into()
    }
}
impl From<serde_json::Error> for Fault {
    fn from(_: serde_json::Error) -> Self {
        "無法讀取 Sprint 設定或資料，請檢查 JSON 格式。".into()
    }
}

fn digest(value: &impl Serialize) -> Result<String> {
    let bytes = serde_json::to_vec(value)?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Iteration {
    pub id: String,
    pub name: String,
    pub path: String,
    pub current: bool,
    pub start: Option<String>,
    pub finish: Option<String>,
}

#[derive(Serialize)]
pub struct Board {
    pub scope: String,
    pub sprint: Iteration,
    pub items: Vec<Item>,
}

trait Source {
    fn iterations(&mut self) -> Result<Vec<Iteration>>;
    fn sprint(&mut self, iteration: &Iteration) -> Result<Vec<Item>>;
    fn portfolio(&mut self) -> Result<Vec<Item>>;
    fn states(&mut self, kind: &str) -> Result<Vec<String>>;
    fn move_card(&mut self, before: &Item, change: &Move) -> Result<()>;
    fn card(&mut self, id: u32) -> Result<Card>;
    fn comments(&mut self, id: u32, cursor: Option<&str>) -> Result<CommentPage>;
    fn parent(&mut self, id: u32) -> Result<Parent> {
        self.card(id).map(|card| card.parent)
    }
    fn validate(&mut self, parent: u32, task: &Fields) -> Result<()>;
    fn create(&mut self, parent: u32, task: &Fields) -> Result<u32>;
}

#[cfg(test)]
#[path = "../../../../Tests/ExternalSources/ExternalSources.Tests.Rust/support/connector.rs"]
mod tests;

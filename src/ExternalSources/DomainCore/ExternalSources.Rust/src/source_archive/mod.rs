//! Immutable, project-scoped replicas. No path received from a client is used for local I/O.
mod application;
mod domain;
pub mod fixed;
mod projection;
mod protocol;
mod publication;
mod receipt;
pub use application::*;
pub use domain::*;
pub use projection::project;
pub use protocol::*;
pub use publication::*;
pub use receipt::{VersionRequirement, check_receipt};

pub const SCHEMA: &str = include_str!("../../../../../BC-Contracts/SourceReplica/schema.json");
pub const PROFILE: &str = "workflow-board/source-replica/1";
pub const MAX_REQUEST: usize = 300_000;
pub const CHUNK: usize = 49_152;
pub const MAX_MANIFEST: usize = 240_000;
pub const FILE: usize = 16_777_216;
pub const VERSION: usize = 33_554_432;
pub const FILES: usize = 1_000;
pub const BATCH: usize = 32;
pub const PAGE: usize = 50;
pub const PAGE_BYTES: usize = 260_000;
pub const COMMANDS: &[&str] = &["replica.begin", "replica.chunk.put", "replica.activate"];
pub const QUERIES: &[&str] = &[
    "replica.capabilities",
    "replica.list",
    "replica.read",
    "replica.manifest",
    "replica.board",
    "replica.file.chunk",
    "replica.chunks.read",
    "replica.operation.get",
];

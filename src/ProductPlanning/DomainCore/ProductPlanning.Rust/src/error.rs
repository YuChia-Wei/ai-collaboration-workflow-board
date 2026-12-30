#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("{0}")]
    Invalid(&'static str),
    #[error("找不到產品。")]
    NotFound,
    #[error("operation_payload_conflict")]
    PayloadConflict,
    #[error("storage_busy")]
    Busy,
    #[error("storage_unavailable")]
    Storage,
    #[error("storage_full")]
    StorageFull,
}

pub type Result<T> = std::result::Result<T, Error>;

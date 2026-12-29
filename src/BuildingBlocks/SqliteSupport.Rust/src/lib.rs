pub mod snapshots;
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Clone, Copy, Debug)]
#[repr(i32)]
pub enum Space {
    Web = 0x57425257,
    Desktop = 0x57425244,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Refused(#[from] board_operations::Fault),
    #[error("{0}")]
    Invalid(&'static str),
    #[error("{0}")]
    Missing(&'static str),
    #[error("{0}")]
    Conflict(&'static str),
    #[error("資料不完整")]
    Incomplete,
    #[error("無法讀寫資料格式")]
    Codec(#[from] serde_json::Error),
    #[error("不支援的資料庫版本或資料空間")]
    Unsupported,
    #[error("資料庫忙碌，請稍後再試")]
    Busy,
    #[error("無法存取 SQLite 資料庫")]
    Database(#[source] rusqlite::Error),
    #[error("無法開啟資料檔")]
    File(#[from] std::io::Error),
}
impl From<board_operations::Rejection> for Error {
    fn from(error: board_operations::Rejection) -> Self {
        use board_operations::Rejection::*;
        match error {
            Invalid(msg) => Self::Invalid(msg),
            Conflict(msg) => Self::Conflict(msg),
            Missing(msg) => Self::Missing(msg),
        }
    }
}
impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        match error.sqlite_error_code() {
            Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked) => {
                Self::Busy
            }
            _ => Self::Database(error),
        }
    }
}

pub type Migration = fn(&Transaction<'_>) -> rusqlite::Result<()>;

#[derive(Clone, Debug)]
pub struct Database {
    path: PathBuf,
    space: Space,
    version: usize,
}

impl Database {
    pub fn open(path: &Path, space: Space, migrations: &[Migration]) -> Result<Self, Error> {
        if path.as_os_str().is_empty() || path == Path::new(":memory:") || migrations.is_empty() {
            return Err(Error::Unsupported);
        }
        let path = std::path::absolute(path)?;
        let db = Self {
            path,
            space,
            version: migrations.len(),
        };
        let mut connection = db.connect(true)?;
        // Check ownership before executing any DDL. Serialize concurrent first opens.
        let tx = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (owner, version) = metadata(&tx)?;
        if owner == 0 && version == 0 && !tx.prepare("SELECT 1 FROM sqlite_schema")?.exists([])? {
            tx.pragma_update(None, "application_id", space as i32)?;
        } else if owner != space as i32 || version == 0 || version > db.version {
            return Err(Error::Unsupported);
        }
        for (index, migrate) in migrations.iter().enumerate().skip(version) {
            migrate(&tx)?;
            tx.pragma_update(None, "user_version", (index + 1) as i32)?;
        }
        tx.commit()?;
        Ok(db)
    }

    fn connect(&self, create: bool) -> Result<Connection, Error> {
        let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        if create {
            flags |= OpenFlags::SQLITE_OPEN_CREATE;
        }
        let conn = Connection::open_with_flags(&self.path, flags)?;
        conn.busy_timeout(Duration::from_secs(3))?;
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        Ok(conn)
    }

    pub fn read<T>(
        &self,
        f: impl FnOnce(&Transaction<'_>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let mut db = self.connection()?;
        let tx = db.transaction()?;
        let result = f(&tx)?;
        tx.commit()?;
        Ok(result)
    }

    pub fn write<T>(
        &self,
        f: impl FnOnce(&Transaction<'_>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let mut db = self.connection()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let result = f(&tx)?;
        tx.commit()?;
        Ok(result)
    }

    pub fn connection(&self) -> Result<Connection, Error> {
        let conn = self.connect(false)?;
        if metadata(&conn)? != (self.space as i32, self.version) {
            return Err(Error::Unsupported);
        }
        Ok(conn)
    }
}

fn metadata(db: &Connection) -> rusqlite::Result<(i32, usize)> {
    Ok((
        db.pragma_query_value(None, "application_id", |r| r.get(0))?,
        db.pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))? as usize,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn first(tx: &Transaction<'_>) -> rusqlite::Result<()> {
        tx.execute_batch("CREATE TABLE entries(name TEXT); INSERT INTO entries VALUES('舊資料');")
    }
    fn upgrade(tx: &Transaction<'_>) -> rusqlite::Result<()> {
        tx.execute_batch("ALTER TABLE entries ADD COLUMN revision INT DEFAULT 1;")
    }
    fn broken(tx: &Transaction<'_>) -> rusqlite::Result<()> {
        upgrade(tx)?;
        first(tx)
    }

    #[test]
    fn upgrade_is_atomic_and_older_or_other_hosts_cannot_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("db");
        let open = |steps: &[Migration]| Database::open(&file, Space::Web, steps);
        let db = open(&[first]).unwrap();
        assert!(open(&[first, broken]).is_err());
        assert!(
            db.connection()
                .unwrap()
                .prepare("SELECT revision FROM entries")
                .is_err()
        );
        let db2 = open(&[first, upgrade]).unwrap();
        assert!(matches!(open(&[first]), Err(Error::Unsupported)));
        assert!(matches!(db.connection(), Err(Error::Unsupported)));
        assert!(matches!(
            Database::open(&file, Space::Desktop, &[first, upgrade]),
            Err(Error::Unsupported)
        ));
        let row: (String, i32) = db2
            .connection()
            .unwrap()
            .query_row("SELECT * FROM entries", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!(row, ("舊資料".into(), 1));
    }

    #[test]
    fn foreign_database_is_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("db");
        Connection::open(&file)
            .unwrap()
            .execute_batch("CREATE TABLE products(id TEXT PRIMARY KEY);")
            .unwrap();
        let before = std::fs::read(&file).unwrap();
        assert!(matches!(
            Database::open(&file, Space::Web, &[first]),
            Err(Error::Unsupported)
        ));
        assert_eq!(std::fs::read(&file).unwrap(), before);
    }
}

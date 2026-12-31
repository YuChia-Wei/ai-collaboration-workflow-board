mod identity;
pub mod snapshots;
mod space;
pub use identity::FileLease;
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
impl Error {
    pub fn is_storage_full(&self) -> bool {
        match self {
            Self::Database(e) => e.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull),
            Self::File(e) => e.kind() == std::io::ErrorKind::StorageFull,
            _ => false,
        }
    }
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

/// Run once in a versioned migration. This marker identifies the logical store
/// even when an in-place restore retains the device and file number.
pub fn migrate_instance(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch(
        "CREATE TABLE board_instance(
            singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
            identifier BLOB NOT NULL CHECK(typeof(identifier) = 'blob' AND length(identifier) = 16));
         INSERT INTO board_instance VALUES (1, randomblob(16));",
    )
}

fn instance(db: &Connection) -> Result<[u8; 16], Error> {
    Ok(db.query_row(
        "SELECT identifier FROM board_instance WHERE singleton=1",
        [],
        |r| r.get(0),
    )?)
}

#[derive(Clone, Debug)]
pub struct Database {
    path: PathBuf,
    read_only: bool,
    identity: identity::Identity,
    instance: [u8; 16],
    lease: Option<std::sync::Arc<FileLease>>,
    space: Space,
    version: usize,
}

impl Database {
    /// Include [migrate_instance] in the schema history of each application.
    pub fn open(path: &Path, space: Space, migrations: &[Migration]) -> Result<Self, Error> {
        Self::open_inner(path, space, migrations, false)
    }

    /// Only existing files at the current schema can be opened as snapshots.
    /// A read must never initialize, migrate or repair the selected database.
    pub fn open_snapshot(
        path: &Path,
        space: Space,
        migrations: &[Migration],
    ) -> Result<Self, Error> {
        Self::open_inner(path, space, migrations, true)
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    fn open_inner(
        path: &Path,
        space: Space,
        migrations: &[Migration],
        read_only: bool,
    ) -> Result<Self, Error> {
        if path.as_os_str().is_empty() || path == Path::new(":memory:") || migrations.is_empty() {
            return Err(Error::Unsupported);
        }
        let path = std::path::absolute(path)?;
        // SQLite's NOFOLLOW also checks parent components on Unix. Resolve OS
        // aliases such as /tmp on macOS once; keep the final filename literal.
        #[cfg(unix)]
        let path = path
            .parent()
            .ok_or(Error::Unsupported)?
            .canonicalize()?
            .join(path.file_name().ok_or(Error::Unsupported)?);
        let existing = match identity::inspect(&path) {
            Ok(info) => Some(info),
            Err(Error::File(e)) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        let new_file = existing.is_none_or(|(_, length)| length == 0);
        if new_file && read_only {
            return Err(Error::Unsupported);
        }
        if !new_file {
            Self::check_file_owner(&path, space, migrations.len(), None)?;
        }
        let mut connection = Self::connect(&path, new_file, read_only)?;
        let (identity, _) = identity::inspect(&path)?;
        if existing.is_some_and(|(key, _)| key != identity) {
            return Err(Error::Unsupported);
        }
        // Check ownership before executing any DDL. Serialize concurrent first opens.
        let behavior = if read_only {
            TransactionBehavior::Deferred
        } else {
            TransactionBehavior::Immediate
        };
        let tx = connection.transaction_with_behavior(behavior)?;
        if identity::inspect(&path)?.0 != identity {
            return Err(Error::Unsupported);
        }
        let (owner, version) = metadata(&tx)?;
        if read_only && version != migrations.len() {
            return Err(Error::Unsupported);
        }
        if new_file
            && owner == 0
            && version == 0
            && !tx.prepare("SELECT 1 FROM sqlite_schema")?.exists([])?
        {
            tx.pragma_update(None, "application_id", space as i32)?;
        } else if owner != space as i32 || version == 0 || version > migrations.len() {
            return Err(Error::Unsupported);
        }
        if version > 0 && version < migrations.len() {
            space::check_upgrade(&path, &tx)?;
        }
        for (index, migrate) in migrations.iter().enumerate().skip(version) {
            migrate(&tx)?;
            tx.pragma_update(None, "user_version", (index + 1) as i32)?;
        }
        let instance = instance(&tx)?;
        tx.commit()?;
        Ok(Self {
            path,
            read_only,
            identity,
            instance,
            lease: None,
            space,
            version: migrations.len(),
        })
    }

    /// A normal SQLite read can first roll back a hot journal. Even that recovery
    /// belongs to the owning application. Inspect just the main file without
    /// recovery, then recheck within the real transaction before migrating.
    fn check_file_owner(
        path: &Path,
        space: Space,
        current: usize,
        expected: Option<[u8; 16]>,
    ) -> Result<(), Error> {
        let mut uri = url::Url::from_file_path(path).map_err(|_| Error::Unsupported)?;
        uri.set_query(Some("immutable=1"));
        let db = Connection::open_with_flags(
            uri.as_str(),
            OpenFlags::SQLITE_OPEN_READ_ONLY
                | OpenFlags::SQLITE_OPEN_URI
                | OpenFlags::SQLITE_OPEN_NOFOLLOW
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let (owner, version) = metadata(&db)?;
        if owner != space as i32 || !(1..=current).contains(&version) {
            return Err(Error::Unsupported);
        }
        if let Some(id) = expected
            && (version != current || instance(&db)? != id)
        {
            return Err(Error::Unsupported);
        }
        Ok(())
    }

    fn connect(path: &Path, create: bool, read_only: bool) -> Result<Connection, Error> {
        let mut flags = OpenFlags::SQLITE_OPEN_NO_MUTEX | OpenFlags::SQLITE_OPEN_NOFOLLOW;
        flags |= if read_only {
            OpenFlags::SQLITE_OPEN_READ_ONLY
        } else {
            OpenFlags::SQLITE_OPEN_READ_WRITE
        };
        if create && !read_only {
            flags |= OpenFlags::SQLITE_OPEN_CREATE;
        }
        let conn = Connection::open_with_flags(path, flags)?;
        if read_only {
            conn.pragma_update(None, "query_only", true)?;
            conn.pragma_update(None, "trusted_schema", false)?;
        }
        conn.busy_timeout(Duration::from_secs(3))?;
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        Ok(conn)
    }

    /// Call immediately after opening a desktop database, before sharing it
    /// or starting any connections. Other data spaces retain their own modes.
    pub fn retain_lease(&mut self, lease: FileLease) -> Result<(), Error> {
        if self.lease.is_some() || !matches!(self.space, Space::Desktop) {
            return Err(Error::Unsupported);
        }
        lease.check()?;
        #[cfg(unix)]
        lease.restrict_desktop(&self.path, self.identity)?;
        self.lease = Some(std::sync::Arc::new(lease));
        Ok(())
    }

    pub fn is_exclusive(&self) -> bool {
        self.lease.is_some()
    }

    fn check_path(&self) -> Result<(), Error> {
        if let Some(lease) = &self.lease {
            lease.check()?;
        }
        if identity::inspect(&self.path)?.0 != self.identity {
            return Err(Error::Unsupported);
        }
        Ok(())
    }

    pub fn read<T>(
        &self,
        f: impl FnOnce(&Transaction<'_>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.transact(TransactionBehavior::Deferred, std::convert::identity, f)
    }

    pub fn write<T>(
        &self,
        f: impl FnOnce(&Transaction<'_>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.transact(TransactionBehavior::Immediate, std::convert::identity, f)
    }

    /// Check the schema inside the same snapshot as the operation. A competing
    /// migrator can change it while a connection waits to acquire its write lock.
    pub fn transact<T, E>(
        &self,
        mode: TransactionBehavior,
        adapt: fn(Error) -> E,
        f: impl FnOnce(&Transaction<'_>) -> Result<T, E>,
    ) -> Result<T, E> {
        self.check_path().map_err(adapt)?;
        Self::check_file_owner(&self.path, self.space, self.version, Some(self.instance))
            .map_err(adapt)?;
        if self.read_only && !matches!(mode, TransactionBehavior::Deferred) {
            return Err(adapt(Error::Unsupported));
        }
        let mut db = Self::connect(&self.path, false, self.read_only).map_err(adapt)?;
        let sql = |e| adapt(Error::from(e));
        let tx = db.transaction_with_behavior(mode).map_err(sql)?;
        self.check_path().map_err(adapt)?;
        if metadata(&tx).map_err(sql)? != (self.space as i32, self.version)
            || instance(&tx).map_err(adapt)? != self.instance
        {
            return Err(adapt(Error::Unsupported));
        }
        let result = f(&tx)?;
        tx.commit().map_err(sql)?;
        Ok(result)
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
        migrate_instance(tx)?;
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
    fn snapshots_never_create_migrate_or_write_even_through_a_deferred_read() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("copy.sqlite");
        let current: &[Migration] = &[first];
        let snapshot = || Database::open_snapshot(&file, Space::Desktop, current);
        assert!(snapshot().is_err());
        assert!(!file.exists());
        drop(Database::open(&file, Space::Desktop, current).unwrap());
        let before = std::fs::read(&file).unwrap();
        assert!(Database::open_snapshot(&file, Space::Web, current).is_err());
        assert!(Database::open_snapshot(&file, Space::Desktop, &[first, upgrade]).is_err());
        let db = snapshot().unwrap();
        assert!(db.is_read_only());
        assert!(db.write::<()>(|_| panic!("writer must not run")).is_err());
        db.read(|tx| {
            assert!(tx.is_readonly(rusqlite::MAIN_DB)?);
            assert!(tx.execute("DELETE FROM entries", []).is_err());
            Ok(())
        })
        .unwrap();
        assert_eq!(std::fs::read(file).unwrap(), before);
    }

    #[test]
    fn upgrade_is_atomic_and_older_or_other_hosts_cannot_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("db");
        let open = |steps: &[Migration]| Database::open(&file, Space::Web, steps);
        let db = open(&[first]).unwrap();
        assert!(open(&[first, broken]).is_err());
        assert!(
            db.read(|tx| Ok(tx.prepare("SELECT revision FROM entries").is_err()))
                .unwrap()
        );
        let db2 = open(&[first, upgrade]).unwrap();
        assert!(matches!(open(&[first]), Err(Error::Unsupported)));
        assert!(matches!(db.read(|_| Ok(())), Err(Error::Unsupported)));
        assert!(matches!(
            Database::open(&file, Space::Desktop, &[first, upgrade]),
            Err(Error::Unsupported)
        ));
        let row: (String, i32) = db2
            .read(|tx| {
                Ok(tx.query_row("SELECT * FROM entries", [], |r| Ok((r.get(0)?, r.get(1)?)))?)
            })
            .unwrap();
        assert_eq!(row, ("舊資料".into(), 1));
    }

    #[test]
    fn a_writer_already_waiting_on_an_upgrade_must_not_enter_the_new_store() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("migrating");
        let old = Database::open(&file, Space::Web, &[first]).unwrap();
        let mut updating = Connection::open(&file).unwrap();
        let migration = updating
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        upgrade(&migration).unwrap();
        migration.pragma_update(None, "user_version", 2).unwrap();

        // A RESERVED lock permits other connections to see the previous version.
        let (started, ready) = std::sync::mpsc::sync_channel(0);
        let (completed, result) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            started.send(()).unwrap();
            completed
                .send(old.write(|tx| {
                    tx.execute("INSERT INTO entries(name) VALUES ('過期寫入')", [])?;
                    Ok(())
                }))
                .unwrap();
        });
        ready.recv().unwrap();
        assert!(matches!(
            result.recv_timeout(Duration::from_millis(250)),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        ));
        migration.commit().unwrap();
        worker.join().unwrap();
        let outcome = result.recv().unwrap();
        assert!(matches!(outcome, Err(Error::Unsupported)), "{outcome:?}");
        let count: u32 = updating
            .query_row("SELECT count(*) FROM entries", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn sqlite_full_after_a_write_does_not_publish_partial_state_or_an_upgrade() {
        fn exhaust(tx: &Transaction<'_>) -> rusqlite::Result<()> {
            let pages: i64 = tx.pragma_query_value(None, "page_count", |r| r.get(0))?;
            // Constrain this connection only. Never fill the host filesystem.
            tx.pragma_update(None, "max_page_count", pages)?;
            tx.execute("UPDATE entries SET name='不應保存'", [])?;
            tx.execute("INSERT INTO entries VALUES(zeroblob(1048576))", [])?;
            Ok(())
        }
        fn full(error: Error) {
            assert!(error.is_storage_full());
            let Error::Database(error) = error else {
                panic!("unexpected error {error:?}")
            };
            assert_eq!(
                error.sqlite_error_code(),
                Some(rusqlite::ErrorCode::DiskFull)
            );
        }
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("limit.sqlite");
        let original = Database::open(&file, Space::Desktop, &[first]).unwrap();
        full(original.write(|tx| Ok(exhaust(tx)?)).unwrap_err());
        full(Database::open(&file, Space::Desktop, &[first, exhaust]).unwrap_err());
        let after = Database::open(&file, Space::Desktop, &[first, upgrade]).unwrap();
        let result: (String, i32, i32) = after
            .read(|tx| {
                Ok(
                    tx.query_row("SELECT name,revision,count(*) FROM entries", [], |r| {
                        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                    })?,
                )
            })
            .unwrap();
        assert_eq!(result, ("舊資料".to_owned(), 1, 1));
    }

    #[test]
    fn initialized_but_empty_foreign_files_are_not_adopted() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("other.sqlite");
        Connection::open(&file)
            .unwrap()
            .execute_batch("CREATE TABLE scratch(id); DROP TABLE scratch;")
            .unwrap();
        let original = std::fs::read(&file).unwrap();
        assert!(original.len() >= 100);
        assert!(matches!(
            Database::open(&file, Space::Web, &[first]),
            Err(Error::Unsupported)
        ));
        assert_eq!(std::fs::read(file).unwrap(), original);
    }

    #[test]
    fn reopening_the_literal_file_name_does_not_interpret_uri_metacharacters() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("早診 #100% .sqlite");
        #[cfg(unix)]
        let file = file.with_extension("sqlite?mode=memory");
        let open = |path: &Path| Database::open(path, Space::Web, &[first]);
        drop(open(&file).unwrap());
        let value: String = open(&file)
            .unwrap()
            .read(|tx| Ok(tx.query_row("SELECT name FROM entries", [], |r| r.get(0))?))
            .unwrap();
        assert_eq!(value, "舊資料");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn system_directory_aliases_are_allowed_but_a_replaced_database_link_is_not() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let alias = dir.path().join("alias");
        symlink(dir.path(), &alias).unwrap();
        let path = alias.join("workspace.sqlite");
        let other = dir.path().join("other.sqlite");
        let live = Database::open(&path, Space::Web, &[first]).unwrap();
        let peer = Database::open(&other, Space::Web, &[first]).unwrap();
        std::fs::rename(&path, dir.path().join("original.sqlite")).unwrap();
        symlink(&other, &path).unwrap();
        assert!(matches!(
            live.write(|tx| {
                tx.execute("DELETE FROM entries", [])?;
                Ok(())
            }),
            Err(Error::Unsupported)
        ));
        let saved: String = peer
            .read(|tx| Ok(tx.query_row("SELECT name FROM entries", [], |r| r.get(0))?))
            .unwrap();
        assert_eq!(saved, "舊資料");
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

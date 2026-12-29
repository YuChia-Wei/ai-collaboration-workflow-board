use crate::{Board, OpenError, Space};
use rusqlite::{Transaction, params};
use std::{fs, path::Path};

/// The intent journal shares the same physical file and backup boundary as the
/// desktop board. Each put/delete is a separate durable commit.
pub(super) fn migrate(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch("CREATE TABLE desktop_intents(scope TEXT NOT NULL, operation TEXT NOT NULL, payload TEXT NOT NULL,
        PRIMARY KEY(scope,operation));")
}

pub(super) fn migrate_binding(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch("CREATE TABLE desktop_account(singleton INTEGER PRIMARY KEY CHECK(singleton=1),principal TEXT NOT NULL);")?;
    tx.execute(
        "INSERT INTO desktop_account VALUES(1,?)",
        [format!("desktop-{}", uuid::Uuid::new_v4())],
    )?;
    records_sqlite::migrate_restores(tx)
}
pub struct Session {
    board: Board,
    principal: String,
}

impl Session {
    pub fn open(dir: &Path) -> Result<Self, OpenError> {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.recursive(true).create(dir)?;
        let dir_info = fs::symlink_metadata(dir)?;
        if !dir_info.is_dir() {
            return Err(OpenError::Unsupported);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if dir_info.uid() != rustix::process::geteuid().as_raw() || dir_info.mode() & 0o022 != 0
            {
                return Err(OpenError::Unsupported);
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if dir_info.file_attributes() & 0x400 != 0 {
                return Err(OpenError::Unsupported);
            }
        }
        let lock_path = dir.join("workflow-rust.lock");
        let db_path = dir.join("desktop-rust.sqlite");
        for path in [&lock_path, &db_path] {
            match fs::symlink_metadata(path) {
                Ok(info) if !info.is_file() => return Err(OpenError::Unsupported),
                Ok(info) => {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::MetadataExt;
                        if info.uid() != rustix::process::geteuid().as_raw() || info.nlink() != 1 {
                            return Err(OpenError::Unsupported);
                        }
                    }
                    #[cfg(not(unix))]
                    let _ = info;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(e) => return Err(e.into()),
            }
        }
        if !lock_path.try_exists()? && fs::read_dir(dir)?.next().is_some() {
            return Err(OpenError::Unsupported);
        }
        let lease = sqlite_support::FileLease::acquire(&lock_path)?;
        let mut lock = lease.file();
        let first = lock.metadata()?.len() == 0;
        if !first {
            use std::io::Read;
            let mut marker = [0u8];
            if lock.metadata()?.len() != 1
                || lock.read_exact(&mut marker).is_err()
                || marker != [0]
                || !db_path.is_file()
                || db_path.metadata()?.len() < 100
            {
                return Err(OpenError::Unsupported);
            }
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if dir_info.permissions().mode() & 0o077 != 0 {
                fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
            }
        }
        let mut board = Board::open(&db_path, Space::Desktop)?;
        if first {
            lock.set_len(1)?;
            lock.sync_all()?
        }
        // Clones retained by background jobs must not outlive the exclusive lease.
        board.database.retain_lease(lease)?;
        let principal: String = board.database.read(|tx| {
            Ok(tx.query_row(
                "SELECT principal FROM desktop_account WHERE singleton=1",
                [],
                |r| r.get(0),
            )?)
        })?;
        if !principal
            .strip_prefix("desktop-")
            .is_some_and(|s| s.parse::<uuid::Uuid>().is_ok())
        {
            return Err(OpenError::Incomplete);
        }
        Ok(Self { board, principal })
    }

    pub fn principal(&self) -> &str {
        &self.principal
    }
    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn remember(&self, scope: &str, operation: &str, payload: &str) -> Result<bool, OpenError> {
        self.board.database.write(|tx| {
            let n = tx.execute(
                "INSERT INTO desktop_intents VALUES(?,?,?) ON CONFLICT(scope,operation)
                 DO UPDATE SET payload=excluded.payload WHERE desktop_intents.payload=excluded.payload",
                params![scope, operation, payload],
            )?;
            Ok(n == 1)
        })
    }

    pub fn pending_in(&self, prefix: &str) -> Result<Vec<(String, String, String)>, OpenError> {
        self.pending_where(prefix, |_| true)
    }

    /// Check the scope suffix before reading payloads. A different binding's
    /// attachment or obsolete command must not block an authorized recovery.
    pub fn pending_where(
        &self,
        prefix: &str,
        visible: impl Fn(&str) -> bool,
    ) -> Result<Vec<(String, String, String)>, OpenError> {
        self.board.database.read(|tx| {
            let mut query = tx.prepare(
                "SELECT scope,operation,payload FROM desktop_intents
                 WHERE substr(scope,1,length(?1))=?1 ORDER BY rowid",
            )?;
            let mut rows = query.query([prefix])?;
            let mut found = vec![];
            while let Some(row) = rows.next()? {
                let scope: String = row.get(0)?;
                if scope.strip_prefix(prefix).is_some_and(&visible) {
                    found.push((scope, row.get(1)?, row.get(2)?));
                }
            }
            Ok(found)
        })
    }

    /// Counts must not deserialize every pending file or transfer just to display a badge.
    pub fn pending_counts(&self) -> Result<Vec<(String, usize)>, OpenError> {
        self.board.database.read(|tx| {
            Ok(tx
                .prepare("SELECT scope,count(*) FROM desktop_intents GROUP BY scope")?
                .query_map([], |row| Ok((row.get(0)?, row.get::<_, u32>(1)? as usize)))?
                .collect::<rusqlite::Result<_>>()?)
        })
    }

    pub fn forget(&self, scope: &str, operation: &str, payload: &str) -> Result<(), OpenError> {
        self.board.database.write(|tx| {
            tx.execute(
                "DELETE FROM desktop_intents WHERE scope=? AND operation=? AND payload=?",
                params![scope, operation, payload],
            )?;
            Ok(())
        })
    }
}

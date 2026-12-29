use crate::{Board, OpenError, Space};
use rusqlite::{Transaction, params};
use std::{
    fs::{self, File},
    path::Path,
};

/// The intent journal shares the same physical file and backup boundary as the
/// desktop board. Each put/delete is a separate durable commit.
pub(super) fn migrate(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    tx.execute_batch("CREATE TABLE desktop_intents(scope TEXT NOT NULL, operation TEXT NOT NULL, payload TEXT NOT NULL,
        PRIMARY KEY(scope,operation));")
}

pub struct Session {
    board: Board,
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
        let lock = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(lock_path)?;
        lock.try_lock().map_err(|err| match err {
            fs::TryLockError::WouldBlock => OpenError::Busy,
            fs::TryLockError::Error(e) => OpenError::File(e),
        })?;
        let first = lock.metadata()?.len() == 0;
        if !first {
            use std::io::Read;
            let mut marker = [0u8];
            if lock.metadata()?.len() != 1
                || (&lock).read_exact(&mut marker).is_err()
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
        board.desktop_lock = Some(std::sync::Arc::new(lock));
        Ok(Self { board })
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn remember(&self, scope: &str, operation: &str, payload: &str) -> Result<bool, OpenError> {
        let n = self.board.database.connection()?.execute(
            "INSERT INTO desktop_intents VALUES(?,?,?) ON CONFLICT(scope,operation)
             DO UPDATE SET payload=excluded.payload WHERE desktop_intents.payload=excluded.payload",
            params![scope, operation, payload],
        )?;
        Ok(n == 1)
    }

    pub fn pending(&self) -> Result<Vec<(String, String, String)>, OpenError> {
        let conn = self.board.database.connection()?;
        Ok(conn
            .prepare("SELECT scope,operation,payload FROM desktop_intents ORDER BY rowid")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?)
    }

    pub fn forget(&self, scope: &str, operation: &str, payload: &str) -> Result<(), OpenError> {
        self.board.database.connection()?.execute(
            "DELETE FROM desktop_intents WHERE scope=? AND operation=? AND payload=?",
            params![scope, operation, payload],
        )?;
        Ok(())
    }
}

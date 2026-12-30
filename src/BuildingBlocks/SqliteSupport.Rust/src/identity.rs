//! Opening a new connection must not silently switch an existing session
//! to a different file, even if its schema and application ID also match.
use crate::Error;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Identity(u64, u64);

// Never open and close another descriptor while a SQLite connection is active.
// Closing it could release process-wide SQLite byte-range locks.
#[cfg(unix)]
fn from_metadata(info: &fs::Metadata) -> Result<(Identity, u64), Error> {
    use std::os::unix::fs::MetadataExt;
    if !info.is_file() || info.nlink() != 1 {
        return Err(Error::Unsupported);
    }
    Ok((Identity(info.dev(), info.ino()), info.len()))
}

#[cfg(windows)]
const OPEN_REPARSE_POINT: u32 = 0x0020_0000;

#[cfg(windows)]
fn from_handle(file: &File) -> Result<(Identity, u64), Error> {
    const DIRECTORY: u64 = 0x10;
    const REPARSE_POINT: u64 = 0x400;
    let info = winapi_util::file::information(file)?;
    if info.file_attributes() & (DIRECTORY | REPARSE_POINT) != 0 || info.number_of_links() != 1 {
        return Err(Error::Unsupported);
    }
    Ok((
        Identity(info.volume_serial_number(), info.file_index()),
        info.file_size(),
    ))
}

pub(super) fn inspect(path: &Path) -> Result<(Identity, u64), Error> {
    #[cfg(unix)]
    return from_metadata(&fs::symlink_metadata(path)?);

    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        if !fs::symlink_metadata(path)?.is_file() {
            return Err(Error::Unsupported);
        }
        let file = File::options()
            .access_mode(0)
            .custom_flags(OPEN_REPARSE_POINT)
            .open(path)?;
        from_handle(&file)
    }
}

/// The sole owner is shared by every clone that can open a connection.
#[derive(Debug)]
pub struct FileLease {
    path: PathBuf,
    file: File,
}

impl FileLease {
    pub fn acquire(path: &Path) -> Result<Self, Error> {
        let path = std::path::absolute(path)?;
        let mut options = File::options();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.custom_flags(OPEN_REPARSE_POINT);
        }
        let file = options
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&path)?;
        file.try_lock().map_err(|err| match err {
            fs::TryLockError::WouldBlock => Error::Busy,
            fs::TryLockError::Error(e) => Error::File(e),
        })?;
        let lease = Self { file, path };
        lease.check()?;
        Ok(lease)
    }

    pub fn file(&self) -> &File {
        &self.file
    }

    /// Only during exclusive startup, after the migration connection has
    /// closed and before the desktop session can create any background jobs.
    #[cfg(unix)]
    pub(super) fn restrict_desktop(&self, path: &Path, expected: Identity) -> Result<(), Error> {
        use rustix::fs::{Mode, OFlags};
        use std::os::unix::fs::PermissionsExt;

        fn restrict(file: &File, info: &fs::Metadata) -> Result<(), Error> {
            let mode = info.permissions().mode();
            if mode & 0o177 != 0 {
                file.set_permissions(fs::Permissions::from_mode(mode & 0o600))?;
            }
            Ok(())
        }

        let info = fs::symlink_metadata(path)?;
        if from_metadata(&info)?.0 != expected {
            return Err(Error::Unsupported);
        }
        if info.permissions().mode() & 0o177 != 0 {
            // Set permissions on the verified file, never on a replaced path.
            let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOFOLLOW | OFlags::CLOEXEC;
            let db = File::from(
                rustix::fs::open(path, flags, Mode::empty()).map_err(std::io::Error::from)?,
            );
            let actual = db.metadata()?;
            if from_metadata(&actual)?.0 != expected {
                return Err(Error::Unsupported);
            }
            restrict(&db, &actual)?;
        }
        restrict(&self.file, &self.file.metadata()?)
    }

    pub(super) fn check(&self) -> Result<(), Error> {
        #[cfg(unix)]
        let (owner, _) = from_metadata(&self.file.metadata()?)?;
        #[cfg(windows)]
        let (owner, _) = from_handle(&self.file)?;
        if inspect(&self.path)?.0 != owner {
            return Err(Error::Unsupported);
        }
        Ok(())
    }
}

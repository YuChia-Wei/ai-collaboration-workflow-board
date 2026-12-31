//! Check that an upgrade can at least journal the original header page.
//! This is a lower bound, not a reservation. Further writes can still fail
//! and must roll back in the migration transaction.
use crate::Error;
use std::{io, path::Path};

pub(super) fn check_upgrade(path: &Path, db: &rusqlite::Connection) -> Result<(), Error> {
    let parent = path.parent().ok_or(Error::Unsupported)?;
    let page_size: u32 = db.pragma_query_value(None, "page_size", |row| row.get(0))?;
    // One sector for the journal header, then page number, page and checksum.
    let journal_minimum = 512 + 4 + u64::from(page_size) + 4;
    if available(parent)? < journal_minimum {
        return Err(Error::File(io::ErrorKind::StorageFull.into()));
    }
    Ok(())
}

#[cfg(unix)]
fn available(parent: &Path) -> io::Result<u64> {
    let info = rustix::fs::statvfs(parent)?;
    let unit = if info.f_frsize == 0 {
        info.f_bsize
    } else {
        info.f_frsize
    };
    Ok(info.f_bavail.saturating_mul(unit))
}

#[cfg(windows)]
fn available(parent: &Path) -> io::Result<u64> {
    use std::{os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let mut directory: Vec<u16> = parent.as_os_str().encode_wide().collect();
    if directory.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if !directory.ends_with(&[b'\\' as u16]) {
        directory.push(b'\\' as u16)
    }
    directory.push(0);
    let mut bytes = 0;
    // SAFETY: the nul-terminated directory and writable u64 remain live for
    // the entire call. The two optional total counters are explicitly null.
    if unsafe {
        GetDiskFreeSpaceExW(
            directory.as_ptr(),
            &mut bytes,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(bytes)
}

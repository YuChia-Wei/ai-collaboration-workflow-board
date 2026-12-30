//! A session can only narrow machine-provisioned access. The owner database,
//! command, environment, display name and credential file cannot supply roles.
use super::super::{Error, Result};
use board_wire::identifier;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::{collections::HashSet, fs::File, io::Read, path::Path};
use subtle::ConstantTimeEq;
use uuid::Uuid;
use zeroize::Zeroizing;

const LIMIT: usize = 256 * 1024;

#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "role", rename_all = "lowercase", deny_unknown_fields)]
pub(super) enum Grant {
    Execute { kind: String },
    Approve { namespace: String },
}

#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Binding {
    pub workspace: String,
    pub product: Uuid,
    pub workflow: String,
    pub subject_id: String,
    pub binding_id: String,
    pub grant: Grant,
    pub expires_at: DateTime<Utc>,
    token_sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    version: u32,
    bindings: Vec<Binding>,
}

fn hex64(value: &[u8]) -> bool {
    value.len() == 64
        && value
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
}

impl Binding {
    fn valid(&self) -> bool {
        self.workspace.strip_prefix("desktop-").is_some_and(|id| {
            id.parse::<Uuid>()
                .is_ok_and(|uid| !uid.is_nil() && uid.to_string() == id)
        }) && !self.product.is_nil()
            && identifier(&self.workflow)
            && identifier(&self.binding_id)
            && !matches!(self.binding_id.as_str(), "desktop-owner" | "local-board")
            && identifier(&self.subject_id)
            && self.subject_id != "local-owner"
            && !self.subject_id.starts_with("desktop-")
            && hex64(self.token_sha256.as_bytes())
            && match &self.grant {
                Grant::Execute { kind } => matches!(kind.as_str(), "human" | "agent"),
                Grant::Approve { namespace } => identifier(namespace),
            }
    }
}

#[derive(Clone)]
pub(super) enum Source {
    Machine,
    #[cfg(test)]
    Fixture(std::path::PathBuf),
}

impl Source {
    fn load(&self) -> Result<Policy> {
        let bytes = match self {
            Self::Machine => machine().ok_or(Error::Access)?,
            #[cfg(test)]
            Self::Fixture(path) => std::fs::read(path).map_err(|_| Error::Access)?,
        };
        Policy::parse(&bytes)
    }

    pub(super) fn authenticate(&self, workspace: &str, credential: &Path) -> Result<Binding> {
        // A removable key file supplies random bytes encoded as one lowercase
        // hexadecimal line. Keep neither it nor its path in the journal.
        if !std::fs::symlink_metadata(credential).is_ok_and(|m| m.is_file()) {
            return Err(Error::Access);
        }
        let file = File::open(credential).map_err(|_| Error::Access)?;
        if !file.metadata().is_ok_and(|m| m.is_file()) {
            return Err(Error::Access);
        }
        let mut token = Zeroizing::new([0_u8; 67]);
        let mut filled = 0;
        while filled < token.len() {
            let n = (&file)
                .read(&mut token[filled..])
                .map_err(|_| Error::Access)?;
            if n == 0 {
                break;
            }
            filled += n;
        }
        let input = &token[..filled];
        let key = input
            .strip_suffix(b"\r\n")
            .or_else(|| input.strip_suffix(b"\n"))
            .unwrap_or(input);
        if !hex64(key) {
            return Err(Error::Access);
        }
        self.load()?
            .select(workspace, &board_wire::digest(key)[7..], Utc::now())
    }

    pub(super) fn check(&self, binding: &Binding, workspace: &str) -> Result<()> {
        let latest = self
            .load()?
            .select(workspace, &binding.token_sha256, Utc::now())?;
        if &latest != binding {
            return Err(Error::Access);
        }
        Ok(())
    }
}

impl Policy {
    fn parse(raw: &[u8]) -> Result<Self> {
        if raw.len() > LIMIT {
            return Err(Error::Access);
        }
        let policy: Self = serde_json::from_slice(raw).map_err(|_| Error::Access)?;
        let mut ids = HashSet::new();
        let mut tokens = HashSet::new();
        if policy.version != 1
            || !policy
                .bindings
                .iter()
                .all(|b| b.valid() && ids.insert(&b.binding_id) && tokens.insert(&b.token_sha256))
        {
            return Err(Error::Access);
        }
        Ok(policy)
    }

    fn select(self, workspace: &str, digest: &str, now: DateTime<Utc>) -> Result<Binding> {
        self.bindings
            .into_iter()
            .find(|b| {
                b.workspace == workspace
                    && b.expires_at > now
                    && bool::from(b.token_sha256.as_bytes().ct_eq(digest.as_bytes()))
            })
            .ok_or(Error::Access)
    }
}

#[cfg(unix)]
fn machine() -> Option<Vec<u8>> {
    #[cfg(target_os = "macos")]
    let path = Path::new("/private/etc/workflow-board-rust-access.json");
    #[cfg(not(target_os = "macos"))]
    let path = Path::new("/etc/workflow-board-rust-access.json");
    installed(path, 0)
}

#[cfg(unix)]
fn installed(path: &Path, administrator: u32) -> Option<Vec<u8>> {
    use std::os::unix::fs::MetadataExt;
    // The system directory is fixed. Check both the path and the opened
    // descriptor so installation races fail closed, even during a rotation.
    let parent = std::fs::symlink_metadata(path.parent()?).ok()?;
    let trusted =
        |meta: &std::fs::Metadata| meta.uid() == administrator && meta.mode() & 0o022 == 0;
    if !parent.is_dir() || !trusted(&parent) {
        return None;
    }
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.nlink() != 1 || !trusted(&meta) {
        return None;
    }
    let file = File::open(path).ok()?;
    let current = file.metadata().ok()?;
    if !trusted(&current) || (meta.dev(), meta.ino()) != (current.dev(), current.ino()) {
        return None;
    }
    let mut bytes = vec![];
    file.take(LIMIT as u64 + 1).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

#[cfg(windows)]
fn machine() -> Option<Vec<u8>> {
    let key = windows_registry::LOCAL_MACHINE
        .open(r"SOFTWARE\WorkflowBoard\RustDesktop")
        .ok()?;
    Some(key.get_string("Participants").ok()?.into_bytes())
}

#[cfg(not(any(windows, unix)))]
fn machine() -> Option<Vec<u8>> {
    None
}

#[cfg(all(unix, test))]
#[test]
fn the_system_policy_must_be_an_administrator_owned_regular_file() {
    use std::{
        fs,
        os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("policy.json");
    let uid = dir.path().metadata().unwrap().uid();
    fs::write(&path, b"{}").unwrap();
    let local = |path: &Path| installed(path, uid);
    assert_eq!(local(&path).as_deref(), Some(b"{}".as_slice()));
    assert!(installed(&path, uid.wrapping_add(1)).is_none());
    let link = dir.path().join("symlink");
    symlink(&path, &link).unwrap();
    assert!(local(&link).is_none());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o666)).unwrap();
    assert!(local(&path).is_none());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o770)).unwrap();
    assert!(local(&path).is_none());
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    fs::hard_link(&path, dir.path().join("copy")).unwrap();
    assert!(local(&path).is_none());
}

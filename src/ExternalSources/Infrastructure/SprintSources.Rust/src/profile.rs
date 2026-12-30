use crate::{Fault, Result, Template, azure::Endpoint, digest, templates};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};
use zeroize::Zeroizing;

pub const DEFAULT_TEMPLATES: &str = include_str!("../../../../BC-Contracts/Sprints/templates.json");
const LIMIT: u64 = 4_000_000;
const CONFIG: &str = "azure.json";

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Mock,
    ReadOnly,
    Write,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub mode: Mode,
    pub collection: String,
    pub project: String,
    pub team: String,
    pub version: String,
    pub saved: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Mock,
            version: "7.0".into(),
            collection: String::new(),
            project: String::new(),
            team: String::new(),
            saved: false,
        }
    }
}

impl Settings {
    pub fn writable(&self) -> bool {
        self.mode != Mode::ReadOnly
    }
    pub fn scope(&self) -> Result<String> {
        if self.mode == Mode::Mock {
            return Ok("mock://澄河/預約服務".into());
        }
        Ok(Endpoint::new(self)?.scope())
    }
    fn binding(&self) -> Result<String> {
        digest(&(
            &self.collection,
            &self.project,
            &self.team,
            &self.version,
            self.mode,
        ))
    }
}

/// The token cannot be debug formatted or serialized. A session is tied to the
/// exact configuration the user acknowledged, including its write permission.
#[derive(Clone)]
pub struct Connection {
    pub(crate) profile: Profile,
    pub(crate) settings: Settings,
    secret: Option<Arc<Zeroizing<String>>>,
}

impl Connection {
    pub fn settings(&self) -> &Settings {
        &self.settings
    }
    pub fn diagnostics(&mut self, enabled: bool) {
        self.profile.diagnostics = enabled
    }
    pub(crate) fn unchanged(&self) -> Result<()> {
        if self.profile.settings()? != self.settings {
            return Err("連線設定已變更，請重新載入連線並預覽。".into());
        }
        Ok(())
    }
    pub(crate) fn token(&self) -> Result<Arc<Zeroizing<String>>> {
        if self.settings.mode == Mode::Mock {
            return Err("模擬來源不使用憑證。".into());
        }
        if let Some(secret) = &self.secret {
            return Ok(Arc::clone(secret));
        }
        if self.settings.saved {
            return Ok(Arc::new(self.profile.saved(&self.settings)?));
        }
        Err("請在桌面版輸入本次 PAT。CLI 實際連線需選擇 Windows 認證管理員。".into())
    }
}

#[derive(Clone)]
pub struct Profile {
    folder: PathBuf,
    diagnostics: bool,
}

impl Profile {
    pub fn open(directory: Option<PathBuf>) -> Result<Self> {
        let path = match directory {
            Some(p) if !p.as_os_str().is_empty() => p,
            Some(_) => return Err("請提供本機資料夾。".into()),
            None => directories::BaseDirs::new()
                .ok_or("找不到本機使用者目錄。")?
                .data_local_dir()
                .join("WorkflowBoard")
                .join("RustSprints"),
        };
        let path = std::path::absolute(path)?;
        #[cfg(windows)]
        crate::windows::local(&path)?;
        fs::create_dir_all(&path)?;
        let folder = fs::canonicalize(path)?;
        #[cfg(windows)]
        crate::windows::local(&folder)?;
        Ok(Self {
            folder,
            diagnostics: false,
        })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }
    pub fn template_path(&self) -> PathBuf {
        self.folder.join("templates.json")
    }
    pub fn connection(&self) -> Result<Connection> {
        Ok(Connection {
            profile: self.clone(),
            settings: self.settings()?,
            secret: None,
        })
    }
    pub fn settings(&self) -> Result<Settings> {
        let Some(json) = self.read(CONFIG)? else {
            return Ok(Settings::default());
        };
        let settings: Settings = serde_json::from_str(&json)?;
        if settings.mode != Mode::Mock {
            Endpoint::new(&settings)?;
        }
        Ok(settings)
    }

    #[cfg(windows)]
    fn target(&self) -> Result<String> {
        let name = self.folder.to_str().ok_or("無法識別設定資料夾。")?;
        Ok(format!(
            "WorkflowBoard/RustSprints/Azure/{}",
            digest(&name.to_uppercase())?
        ))
    }

    fn saved(&self, settings: &Settings) -> Result<Zeroizing<String>> {
        #[cfg(windows)]
        {
            crate::windows::read_credential(&self.target()?, &settings.binding()?)
        }
        #[cfg(not(windows))]
        {
            let _ = settings.binding()?;
            Err("實際連線需要 Windows。".into())
        }
    }

    pub fn configure(
        &self,
        mut settings: Settings,
        token: Zeroizing<String>,
        remember: bool,
    ) -> Result<Connection> {
        let _guard = self.acquire()?;
        if settings.mode == Mode::Mock {
            // Never save unvalidated form contents when returning to offline use.
            let mut clean = self.settings().unwrap_or_default();
            #[cfg(windows)]
            if clean.saved {
                crate::windows::forget_credential(&self.target()?)?;
            }
            clean.mode = Mode::Mock;
            clean.saved = false;
            self.write(CONFIG, &clean)?;
            return self.connection();
        }
        let endpoint = Endpoint::new(&settings)?;
        settings.collection = endpoint.collection();
        settings.saved = remember;
        let token = if token.is_empty() {
            let prior = self.settings()?;
            if !prior.saved || prior.binding()? != settings.binding()? {
                return Err(
                    "請輸入 PAT。變更伺服器、專案、團隊、版本或讀寫權限後須重新輸入。".into(),
                );
            }
            self.saved(&prior)?
        } else {
            token
        };
        check_secret(&token)?;
        self.enable(&settings, &token)?;
        self.write(CONFIG, &settings)?;
        Ok(Connection {
            settings,
            profile: self.clone(),
            secret: (!remember).then(|| Arc::new(token)),
        })
    }

    #[cfg(windows)]
    fn enable(&self, settings: &Settings, token: &str) -> Result<()> {
        let target = self.target()?;
        if settings.saved {
            crate::windows::save_credential(&target, &settings.binding()?, token)
        } else if self.settings()?.saved {
            crate::windows::forget_credential(&target)
        } else {
            Ok(())
        }
    }

    #[cfg(not(windows))]
    fn enable(&self, _: &Settings, _: &str) -> Result<()> {
        Err("實際連線需要 Windows。".into())
    }

    pub fn template_text(&self) -> Result<String> {
        if let Some(text) = self.read("templates.json")? {
            return Ok(text);
        }
        let _guard = self.acquire()?;
        if let Some(text) = self.read("templates.json")? {
            return Ok(text);
        }
        self.store("templates.json", DEFAULT_TEMPLATES.as_bytes())?;
        Ok(DEFAULT_TEMPLATES.into())
    }
    pub fn templates(&self) -> Result<Vec<Template>> {
        Ok(templates(&self.template_text()?)?)
    }
    pub fn save_templates(&self, text: &str, original: &str) -> Result<()> {
        let _guard = self.acquire()?;
        if self.read("templates.json")?.as_deref() != Some(original) {
            return Err("範本已由其他視窗修改，請重新開啟範本。".into());
        }
        templates(text)?;
        self.store("templates.json", text.as_bytes())
    }

    pub(crate) fn path(&self, name: &str) -> Result<PathBuf> {
        let path = self.folder.join(name);
        match path.symlink_metadata() {
            Ok(m) if !m.is_file() || m.is_symlink() => Err("請使用一般本機檔案。".into()),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(path),
        }
    }
    pub(crate) fn acquire(&self) -> Result<File> {
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.path("sprint.lock")?)?;
        lock.try_lock()
            .map_err(|_| "另一個視窗或 CLI 正在處理開單或設定，請稍候重新預覽。")?;
        Ok(lock)
    }
    pub(crate) fn read(&self, name: &str) -> Result<Option<String>> {
        let f = match File::open(self.path(name)?) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let mut text = String::new();
        f.take(LIMIT + 1).read_to_string(&mut text)?;
        if text.len() as u64 > LIMIT {
            return Err("檔案過大，請檢查 Sprint 資料夾。".into());
        }
        Ok(Some(text))
    }
    pub(crate) fn write(&self, name: &str, value: &impl Serialize) -> Result<()> {
        self.store(name, &serde_json::to_vec_pretty(value)?)
    }
    fn store(&self, name: &str, bytes: &[u8]) -> Result<()> {
        if bytes.len() as u64 > LIMIT {
            return Err("設定或模擬資料超過檔案限制。".into());
        }
        let dest = self.path(name)?;
        let mut temp = tempfile::NamedTempFile::new_in(&self.folder)?;
        temp.write_all(bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(dest).map_err(|e| e.error)?;
        Ok(())
    }

    pub(crate) fn record(
        &self,
        operation: &'static str,
        start: Instant,
        http: Option<u16>,
        failure: Option<&Fault>,
    ) {
        if !self.diagnostics {
            return;
        }
        // Only static operation names and machine codes enter diagnostics.
        // Logging failures must not change the outcome of a provider write.
        let _ = (|| -> Result<()> {
            let path = self.path("sprint.log")?;
            if path.metadata().is_ok_and(|m| m.len() > 256 * 1024 - 256) {
                fs::rename(&path, self.path("sprint.previous.log")?)?;
            }
            let mut log = OpenOptions::new().append(true).create(true).open(path)?;
            writeln!(
                log,
                "{} op={} http={} win32={} elapsedMs={} failed={}",
                chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ"),
                operation,
                http.unwrap_or(0),
                failure.and_then(|f| f.win32).unwrap_or(0),
                start.elapsed().as_millis(),
                failure.is_some()
            )?;
            Ok(())
        })();
    }
}

pub(crate) fn check_secret(token: &str) -> Result<()> {
    if !(1..=1024).contains(&token.len()) || !token.bytes().all(|c| c.is_ascii_graphic()) {
        return Err("PAT 不可為空白或含有空格、換行等字元。".into());
    }
    Ok(())
}

//! The desktop and offline verifier have no Python dependency. Only an explicit
//! Framework import starts the selected local interpreter. No shell or disk IPC.
use super::{Result, Source, Value, catalog};
use std::{
    ffi::OsString,
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::Duration,
};

pub(super) struct Bridge {
    child: Child,
    input: ChildStdin,
    lines: Receiver<Vec<u8>>,
}

impl Bridge {
    pub fn start(python: &Path, root: &Path, config: &Path) -> Result<Self> {
        if !python.is_absolute()
            || !python.is_file()
            || !root.is_absolute()
            || !config.is_absolute()
            || !config.is_file()
            || !root
                .join("src/skills/workflow-records/tools/workflow_records")
                .is_dir()
        {
            return Err("invalid_framework_paths");
        }
        #[cfg(windows)]
        if !python
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
        {
            return Err("invalid_interpreter");
        }
        let mut command = Command::new(python);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        command.env_clear();
        // SourceStore checks the repository identity with git rev-parse. Do not
        // forward the user's credentials, relative search paths or Python setup.
        let git = if cfg!(windows) { "git.exe" } else { "git" };
        let path = std::env::var_os("PATH").ok_or("git_unavailable")?;
        let bin = std::env::split_paths(&path)
            .find(|dir| dir.is_absolute() && dir.join(git).is_file())
            .ok_or("git_unavailable")?;
        command
            .env("PATH", bin)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            );
        for key in [
            "SystemRoot",
            "WINDIR",
            "SystemDrive",
            "TEMP",
            "TMP",
            "TMPDIR",
            "SQLITE_TMPDIR",
            "LANG",
            "LC_ALL",
        ] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let mut child = command
            .args(["-I", "-B", "-X", "utf8", "-c", include_str!("bridge.py")])
            .arg(root)
            .arg(config)
            .args([catalog::STORE, catalog::REPOSITORY])
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "interpreter_unavailable")?;
        let input = child.stdin.take().ok_or("bridge_unavailable")?;
        let stdout = child.stdout.take().ok_or("bridge_unavailable")?;
        let (tx, lines) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut line = Vec::new();
                if reader
                    .by_ref()
                    .take(LIMIT + 1)
                    .read_until(b'\n', &mut line)
                    .is_err()
                    || !line.ends_with(b"\n")
                    || line.len() as u64 > LIMIT
                    || tx.send(line).is_err()
                {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            input,
            lines,
        })
    }
}

const LIMIT: u64 = 2_097_152;

impl Source for Bridge {
    fn read(&mut self, op: &str, mut args: Value) -> Result<Value> {
        args["operation"] = op.into();
        let mut request = serde_json::to_vec(&args).map_err(|_| "invalid_request")?;
        request.push(b'\n');
        self.input
            .write_all(&request)
            .map_err(|_| "framework_unavailable")?;
        let line = self
            .lines
            .recv_timeout(Duration::from_secs(45))
            .map_err(|e| match e {
                mpsc::RecvTimeoutError::Timeout => "framework_timeout",
                mpsc::RecvTimeoutError::Disconnected => "framework_unavailable",
            })?;
        let mut reply =
            board_wire::parse(&line, LIMIT as usize).map_err(|_| "invalid_framework_response")?;
        if let Some(code) = reply["error"].as_str() {
            return Err(match code {
                "wrong_store" => "wrong_store",
                "invalid_config" => "invalid_config",
                "invalid_database" => "invalid_database",
                "invalid_framework" => "invalid_framework",
                "framework_read_failed" => "framework_read_failed",
                _ => "framework_unavailable",
            });
        }
        if !reply["result"].is_object() {
            return Err("invalid_framework_response");
        }
        Ok(reply["result"].take())
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub(crate) fn run(args: &[OsString]) -> Result<Value> {
    let mut flags = std::collections::BTreeMap::new();
    for pair in args.chunks(2) {
        let [name, value] = pair else {
            return Err("invalid_arguments");
        };
        let key = name.to_str().ok_or("invalid_arguments")?;
        if !matches!(
            key,
            "--python" | "--root" | "--config" | "--output" | "--apply"
        ) || value.is_empty()
            || flags.insert(key, value).is_some()
        {
            return Err("invalid_arguments");
        }
    }
    let path = |key| flags.get(key).map(Path::new).ok_or("invalid_arguments");
    let output = path("--output")?;
    let pin = flags
        .get("--apply")
        .map(|x| x.to_str().ok_or("invalid_arguments"))
        .transpose()?;
    let mut source = Bridge::start(path("--python")?, path("--root")?, path("--config")?)?;
    super::import(&mut source, output, pin)
}

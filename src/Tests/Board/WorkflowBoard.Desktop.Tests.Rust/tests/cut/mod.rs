//! Hold the writer in a child process, then interrupt it without unwinding.
use rusqlite::Connection;
use std::{
    path::Path,
    process::Child,
    time::{Duration, Instant},
};

pub struct Process(pub Child);

impl Process {
    pub fn wait_for(&mut self, ready: &Path, locked: Option<&Connection>) {
        let start = Instant::now();
        let mut held = 0;
        loop {
            assert!(
                start.elapsed() < Duration::from_secs(15),
                "child did not reach {ready:?}"
            );
            assert!(
                self.0.try_wait().unwrap().is_none(),
                "child exited before interruption"
            );
            if ready.is_file() {
                let Some(probe) = locked else { return };
                // Ignore a brief writer lock taken while verifying the existing intent.
                if writer_holds_lock(probe) {
                    held += 1;
                    if held == 5 {
                        return;
                    }
                } else {
                    held = 0;
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    pub fn terminate(&mut self) {
        self.0.kill().unwrap();
        assert!(!self.0.wait().unwrap().success());
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn writer_holds_lock(probe: &Connection) -> bool {
    match probe.execute_batch("BEGIN IMMEDIATE; ROLLBACK") {
        Ok(()) => false,
        Err(error) if error.sqlite_error_code() == Some(rusqlite::ErrorCode::DatabaseBusy) => true,
        Err(error) => panic!("unexpected probe error: {error}"),
    }
}

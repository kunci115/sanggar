//! Keeps the engine process alive and never leaves it behind.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// How to launch the engine.
#[derive(Clone, Debug)]
pub struct Launch {
    /// Executable.
    pub program: PathBuf,
    /// Its arguments.
    pub args: Vec<String>,
    /// File that receives stdout and stderr.
    pub log: Option<PathBuf>,
    /// File remembering the engine's process id, to reap one left by a killed application.
    pub pid_file: Option<PathBuf>,
    /// How long the engine may take to answer.
    pub startup_timeout: Duration,
}

/// Owns at most one engine process.
#[derive(Debug)]
pub struct Supervisor {
    launch: Launch,
    child: Option<Child>,
}

impl Supervisor {
    /// A supervisor that has not started anything yet.
    ///
    /// # Complexity
    /// O(1).
    pub fn new(launch: Launch) -> Self {
        Self {
            launch,
            child: None,
        }
    }

    /// Process id of the running engine.
    ///
    /// # Complexity
    /// O(1).
    pub fn pid(&mut self) -> Option<u32> {
        let child = self.child.as_mut()?;
        match child.try_wait() {
            Ok(None) => Some(child.id()),
            _ => {
                self.child = None;
                None
            }
        }
    }

    /// Starts the engine unless it runs, then waits until `ready` answers `true`.
    ///
    /// # Complexity
    /// O(p) for p readiness probes.
    pub fn ensure_running(&mut self, mut ready: impl FnMut() -> bool) -> Result<(), String> {
        if self.pid().is_some() {
            return Ok(());
        }
        self.reap_orphan();
        self.child = Some(
            self.spawn()
                .map_err(|e| format!("cannot start engine: {e}"))?,
        );
        self.record()?;
        let deadline = Instant::now() + self.launch.startup_timeout;
        loop {
            let answered = ready();
            // Checked after the probe: another process may be answering on the same port.
            if self.pid().is_none() {
                return Err("engine exited during startup".to_owned());
            }
            if answered {
                return Ok(());
            }
            if Instant::now() >= deadline {
                self.stop();
                return Err("engine did not become ready in time".to_owned());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Kills the engine and reaps it.
    ///
    /// # Complexity
    /// O(1).
    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            // Both fail only when the process is already gone.
            let _ = child.kill();
            let _ = child.wait();
            if let Some(path) = &self.launch.pid_file {
                let _ = std::fs::remove_file(path);
            }
        }
    }

    /// Writes the running engine's id to the pid file.
    ///
    /// # Complexity
    /// O(1).
    fn record(&self) -> Result<(), String> {
        let (Some(path), Some(child)) = (&self.launch.pid_file, &self.child) else {
            return Ok(());
        };
        std::fs::write(path, child.id().to_string())
            .map_err(|e| format!("cannot record the engine pid: {e}"))
    }

    /// Kills the process named in the pid file, if it still runs our program.
    ///
    /// # Complexity
    /// O(1) processes.
    fn reap_orphan(&self) {
        let Some(path) = &self.launch.pid_file else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        let Ok(pid) = text.trim().parse::<u32>() else {
            return;
        };
        // The id may have been reused by an unrelated process, so compare the executable.
        let pid = pid.to_string();
        let Ok(found) = Command::new("/bin/ps")
            .args(["-o", "comm=", "-p", &pid])
            .output()
        else {
            return;
        };
        let name = String::from_utf8_lossy(&found.stdout);
        if Path::new(name.trim()) == self.launch.program {
            let _ = Command::new("/bin/kill").args(["-9", &pid]).status();
        }
    }

    /// Launches the process with its output sent to the log, never to an unread pipe.
    ///
    /// # Complexity
    /// O(a) in the number of arguments.
    fn spawn(&self) -> std::io::Result<Child> {
        let mut command = Command::new(&self.launch.program);
        command.args(&self.launch.args).stdin(Stdio::null());
        match &self.launch.log {
            Some(path) => {
                let log = File::options().create(true).append(true).open(path)?;
                command.stdout(log.try_clone()?).stderr(log);
            }
            None => {
                command.stdout(Stdio::null()).stderr(Stdio::null());
            }
        }
        command.spawn()
    }
}

impl Drop for Supervisor {
    /// The engine must not outlive the application.
    ///
    /// # Complexity
    /// O(1).
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sleeper(timeout_ms: u64) -> Supervisor {
        Supervisor::new(Launch {
            program: "/bin/sleep".into(),
            args: vec!["30".into()],
            log: None,
            pid_file: None,
            startup_timeout: Duration::from_millis(timeout_ms),
        })
    }

    fn alive(pid: u32) -> bool {
        Command::new("/bin/kill")
            .args(["-0", &pid.to_string()])
            .output()
            .unwrap()
            .status
            .success()
    }

    #[test]
    fn starts_once_and_reuses_the_process() {
        let mut supervisor = sleeper(1000);
        supervisor.ensure_running(|| true).unwrap();
        let first = supervisor.pid().unwrap();
        supervisor.ensure_running(|| true).unwrap();
        assert_eq!(supervisor.pid(), Some(first));
    }

    #[test]
    fn starts_again_after_the_process_is_killed() {
        let mut supervisor = sleeper(1000);
        supervisor.ensure_running(|| true).unwrap();
        let first = supervisor.pid().unwrap();
        Command::new("/bin/kill")
            .args(["-9", &first.to_string()])
            .status()
            .unwrap();
        while supervisor.pid().is_some() {
            std::thread::sleep(Duration::from_millis(10));
        }
        supervisor.ensure_running(|| true).unwrap();
        assert_ne!(supervisor.pid(), Some(first));
    }

    #[test]
    fn kills_an_engine_that_never_becomes_ready() {
        let mut supervisor = sleeper(100);
        assert!(supervisor.ensure_running(|| false).is_err());
        assert_eq!(supervisor.pid(), None);
    }

    #[test]
    fn reports_an_engine_that_exits_during_startup() {
        let mut supervisor = Supervisor::new(Launch {
            program: "/usr/bin/false".into(),
            args: Vec::new(),
            log: None,
            pid_file: None,
            startup_timeout: Duration::from_secs(5),
        });
        let error = supervisor.ensure_running(|| false).unwrap_err();
        assert!(error.contains("exited"), "{error}");
    }

    #[test]
    fn leaves_no_process_behind_when_dropped() {
        let mut supervisor = sleeper(1000);
        supervisor.ensure_running(|| true).unwrap();
        let pid = supervisor.pid().unwrap();
        drop(supervisor);
        assert!(!alive(pid));
    }

    /// A supervisor of `sleep` that records its engine in `pid_file`.
    fn recording(pid_file: &std::path::Path) -> Supervisor {
        Supervisor::new(Launch {
            program: "/bin/sleep".into(),
            args: vec!["30".into()],
            log: None,
            pid_file: Some(pid_file.to_owned()),
            startup_timeout: Duration::from_secs(1),
        })
    }

    fn pid_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("sanggar-{name}-{}.pid", std::process::id()))
    }

    #[test]
    fn reaps_an_engine_left_by_a_previous_run() {
        let path = pid_path("stale");
        let mut orphan = Command::new("/bin/sleep").arg("30").spawn().unwrap();
        std::fs::write(&path, orphan.id().to_string()).unwrap();
        let mut supervisor = recording(&path);
        supervisor.ensure_running(|| true).unwrap();
        assert!(!orphan.wait().unwrap().success());
        let recorded = std::fs::read_to_string(&path).unwrap();
        assert_eq!(recorded, supervisor.pid().unwrap().to_string());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn spares_another_program_that_reuses_the_process_id() {
        let path = pid_path("reused");
        let mut bystander = Command::new("/usr/bin/tail")
            .args(["-f", "/dev/null"])
            .spawn()
            .unwrap();
        std::fs::write(&path, bystander.id().to_string()).unwrap();
        recording(&path).ensure_running(|| true).unwrap();
        assert!(bystander.try_wait().unwrap().is_none());
        bystander.kill().unwrap();
        bystander.wait().unwrap();
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn forgets_the_process_id_once_stopped() {
        let path = pid_path("stopped");
        let mut supervisor = recording(&path);
        supervisor.ensure_running(|| true).unwrap();
        supervisor.stop();
        assert!(!path.exists());
    }
}

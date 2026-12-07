//! Keeps the engine process alive and never leaves it behind.

use std::fs::File;
use std::path::PathBuf;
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
        self.child = Some(
            self.spawn()
                .map_err(|e| format!("cannot start engine: {e}"))?,
        );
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
}

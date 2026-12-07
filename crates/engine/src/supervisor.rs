//! Keeps the engine process alive and never leaves it behind.

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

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
pub struct Supervisor {}

impl Supervisor {
    /// A supervisor that has not started anything yet.
    ///
    /// # Complexity
    /// O(1).
    pub fn new(_launch: Launch) -> Self {
        Self {}
    }

    /// Process id of the running engine.
    ///
    /// # Complexity
    /// O(1).
    pub fn pid(&mut self) -> Option<u32> {
        None
    }

    /// Starts the engine unless it runs, then waits until `ready` answers `true`.
    ///
    /// # Complexity
    /// O(p) for p readiness probes.
    pub fn ensure_running(&mut self, _ready: impl FnMut() -> bool) -> Result<(), String> {
        let _ = Command::new("true");
        Ok(())
    }

    /// Kills the engine and reaps it.
    ///
    /// # Complexity
    /// O(1).
    pub fn stop(&mut self) {}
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

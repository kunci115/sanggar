//! Accepts jobs and runs them one at a time on a background thread.

use std::path::PathBuf;
use std::time::Duration;

use sanggar_core::job::Request;
use sanggar_core::queue::JobId;
use sanggar_engine::runner::Backend;
use sanggar_models::manifest::Manifest;
use sanggar_store::queue::Job;

use crate::layout::Layout;

/// Why the studio refused or failed.
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// Another instance uses the same folder.
    AlreadyRunning,
    /// The request is not acceptable.
    Invalid(String),
    /// No such job, or it already ended.
    NotRunnable,
    /// Disk or database trouble.
    Storage(String),
}

/// A download in progress.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    /// File being fetched.
    pub file: String,
    /// Bytes present.
    pub have: u64,
    /// Bytes expected.
    pub total: u64,
}

/// A running studio. Dropping it stops the engine and leaves unfinished work for next time.
pub struct Studio {}

impl Drop for Studio {
    /// Stops the worker.
    ///
    /// # Complexity
    /// O(1).
    fn drop(&mut self) {}
}

impl Studio {
    /// Opens the folder, resumes interrupted work and starts the worker.
    ///
    /// # Complexity
    /// O(log n) in the number of jobs ever stored.
    pub fn start(
        _layout: Layout,
        _manifest: Manifest,
        _backend: impl Backend + Send + 'static,
        _poll_every: Duration,
    ) -> Result<Self, Error> {
        Err(Error::NotRunnable)
    }

    /// Queues a job.
    ///
    /// # Complexity
    /// O(log n + p) for a prompt of length p.
    pub fn submit(&self, _request: &Request) -> Result<JobId, Error> {
        Err(Error::NotRunnable)
    }

    /// Cancels a waiting or running job.
    ///
    /// # Complexity
    /// O(log n).
    pub fn cancel(&self, _id: JobId) -> Result<(), Error> {
        Err(Error::NotRunnable)
    }

    /// One job.
    ///
    /// # Complexity
    /// O(log n).
    pub fn job(&self, _id: JobId) -> Result<Option<Job>, Error> {
        Ok(None)
    }

    /// The newest jobs first.
    ///
    /// # Complexity
    /// O(k + log n) for k jobs.
    pub fn jobs(&self, _limit: u32) -> Result<Vec<Job>, Error> {
        Ok(Vec::new())
    }

    /// The image of a finished job.
    ///
    /// # Complexity
    /// O(1).
    pub fn image(&self, _id: JobId) -> Option<PathBuf> {
        None
    }

    /// Expected seconds for a request, from recent history.
    ///
    /// # Complexity
    /// O(k log k) for the k jobs considered.
    pub fn estimate(&self, _request: &Request) -> Option<f64> {
        None
    }

    /// The model file being downloaded, if any.
    ///
    /// # Complexity
    /// O(1).
    pub fn download(&self) -> Option<Download> {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use sanggar_core::job::{Failure, State};
    use sanggar_engine::protocol::Report;
    use sanggar_engine::runner::BackendError;

    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\0IHDR\0\0\0\0\0\0\0\0IEND\0\0\0\0";

    /// Finishes at once, or never until cancelled.
    struct Fake {
        finishes: bool,
        cancelled: bool,
    }

    impl Backend for Fake {
        fn ensure_running(&mut self) -> Result<(), BackendError> {
            Ok(())
        }
        fn restart(&mut self) -> Result<(), BackendError> {
            Ok(())
        }
        fn submit(&mut self, _: &Request, _: bool) -> Result<String, BackendError> {
            self.cancelled = false;
            Ok("job".into())
        }
        fn poll(&mut self, _: &str) -> Result<Report, BackendError> {
            Ok(if self.cancelled {
                Report::Cancelled
            } else if self.finishes {
                Report::Completed(vec![PNG.to_vec()])
            } else {
                Report::Working(Some(State::Loading))
            })
        }
        fn cancel(&mut self, _: &str) -> Result<(), BackendError> {
            self.cancelled = true;
            Ok(())
        }
    }

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("sanggar-app-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }

        fn start(&self, finishes: bool) -> Studio {
            self.try_start(finishes, Vec::new()).unwrap()
        }

        fn try_start(
            &self,
            finishes: bool,
            files: Vec<sanggar_models::manifest::ModelFile>,
        ) -> Result<Studio, Error> {
            let manifest = Manifest {
                id: "m".into(),
                name: "M".into(),
                files,
            };
            let engine = Fake {
                finishes,
                cancelled: false,
            };
            Studio::start(
                Layout::new(&self.0),
                manifest,
                engine,
                Duration::from_millis(2),
            )
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn request(prompt: &str) -> Request {
        Request {
            prompt: prompt.into(),
            width: 512,
            height: 512,
            steps: 8,
            seed: 7,
        }
    }

    /// Waits until the job satisfies `wanted`.
    fn wait(studio: &Studio, id: JobId, wanted: impl Fn(State) -> bool) -> State {
        let started = Instant::now();
        loop {
            let state = studio.job(id).unwrap().unwrap().state;
            if wanted(state) {
                return state;
            }
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "stuck in {state:?}"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn allows_one_instance_per_folder() {
        let folder = Folder::new("lock");
        let first = folder.start(true);
        let second = folder.try_start(true, Vec::new()).map(|_| ());
        assert_eq!(second, Err(Error::AlreadyRunning));
        drop(first);
        folder.start(true);
    }

    #[test]
    fn makes_an_image_that_remembers_its_settings() {
        let folder = Folder::new("done");
        let studio = folder.start(true);
        assert_eq!(studio.estimate(&request("a")), None);
        let id = studio.submit(&request("kopi")).unwrap();
        assert_eq!(wait(&studio, id, State::is_terminal), State::Done);
        let image = std::fs::read(studio.image(id).unwrap()).unwrap();
        assert_eq!(
            sanggar_media::metadata::read(&image).unwrap().prompt,
            "kopi"
        );
        assert!(studio.estimate(&request("a")).is_some());
        assert_eq!(studio.jobs(5).unwrap().len(), 1);
    }

    #[test]
    fn queues_nothing_it_would_refuse() {
        let folder = Folder::new("invalid");
        let studio = folder.start(true);
        assert!(matches!(
            studio.submit(&request(" ")),
            Err(Error::Invalid(_))
        ));
        assert!(studio.jobs(5).unwrap().is_empty());
    }

    #[test]
    fn cancels_waiting_and_running_jobs() {
        let folder = Folder::new("cancel");
        let studio = folder.start(false);
        let running = studio.submit(&request("a")).unwrap();
        let waiting = studio.submit(&request("b")).unwrap();
        wait(&studio, running, |s| s == State::Loading);
        studio.cancel(waiting).unwrap();
        assert_eq!(
            studio.job(waiting).unwrap().unwrap().state,
            State::Cancelled
        );
        studio.cancel(running).unwrap();
        assert_eq!(wait(&studio, running, State::is_terminal), State::Cancelled);
        assert_eq!(studio.cancel(running), Err(Error::NotRunnable));
        assert_eq!(studio.image(running), None);
    }

    #[test]
    fn resumes_what_closing_interrupted() {
        let folder = Folder::new("resume");
        let studio = folder.start(false);
        let id = studio.submit(&request("a")).unwrap();
        wait(&studio, id, |s| s == State::Loading);
        drop(studio);
        let studio = folder.start(true);
        assert_eq!(wait(&studio, id, State::is_terminal), State::Done);
    }

    #[test]
    fn fails_the_job_when_a_model_cannot_be_downloaded() {
        let folder = Folder::new("download");
        let missing = sanggar_models::manifest::ModelFile {
            name: "w".into(),
            url: "http://127.0.0.1:1/w".into(),
            size: 1,
            sha256: "0".repeat(64),
        };
        let studio = folder.try_start(true, vec![missing]).unwrap();
        let id = studio.submit(&request("a")).unwrap();
        let state = wait(&studio, id, State::is_terminal);
        assert_eq!(state, State::Failed(Failure::Download));
    }
}

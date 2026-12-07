//! A job queue that survives the application.

use std::path::Path;

use sanggar_core::job::{Request, State};
use sanggar_core::queue::{JobId, JobQueue, QueueError};

/// Why the store refused or failed.
#[derive(Debug)]
pub enum Error {
    /// The queue rules forbid it.
    Queue(QueueError),
    /// SQLite failed.
    Sql(rusqlite::Error),
    /// A row holds something this version cannot read.
    Corrupt(String),
}

/// Jobs kept in a SQLite file.
#[derive(Debug)]
pub struct SqliteQueue {
    _path: std::path::PathBuf,
}

impl SqliteQueue {
    /// Opens or creates the database.
    ///
    /// # Complexity
    /// O(1) for an existing database.
    pub fn open(path: &Path) -> Result<Self, Error> {
        Ok(Self {
            _path: path.to_owned(),
        })
    }

    /// Adds a job at the back.
    ///
    /// # Complexity
    /// O(log n) in the number of jobs.
    pub fn submit(&mut self, _request: &Request) -> Result<JobId, Error> {
        Ok(JobId::new(0))
    }

    /// What a job was asked to do.
    ///
    /// # Complexity
    /// O(log n) in the number of jobs.
    pub fn request(&self, _id: JobId) -> Result<Option<Request>, Error> {
        Ok(None)
    }
}

impl JobQueue for SqliteQueue {
    type Error = Error;

    /// Reads one row.
    ///
    /// # Complexity
    /// O(log n).
    fn state(&self, _id: JobId) -> Result<Option<State>, Error> {
        Ok(None)
    }

    /// Picks the oldest waiting row through an index.
    ///
    /// # Complexity
    /// O(log n).
    fn start_next(&mut self) -> Result<Option<JobId>, Error> {
        Ok(None)
    }

    /// Updates one row.
    ///
    /// # Complexity
    /// O(log n).
    fn advance(&mut self, _id: JobId, _next: State) -> Result<(), Error> {
        Ok(())
    }

    /// Puts the running row back in line.
    ///
    /// # Complexity
    /// O(log n).
    fn recover(&mut self) -> Result<(), Error> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// A database file removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("sanggar-db-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn open(&self) -> SqliteQueue {
            SqliteQueue::open(&self.0.join("jobs.db")).unwrap()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn request(prompt: &str) -> Request {
        Request {
            prompt: prompt.into(),
            width: 512,
            height: 256,
            steps: 8,
            seed: -3,
        }
    }

    #[test]
    fn keeps_requests_and_states_after_reopening() {
        let scratch = Scratch::new("reopen");
        let mut queue = scratch.open();
        let id = queue.submit(&request("it's \"quoted\"")).unwrap();
        drop(queue);
        let queue = scratch.open();
        let stored = queue.request(id).unwrap().unwrap();
        assert_eq!(stored.prompt, "it's \"quoted\"");
        assert_eq!(
            (stored.width, stored.height, stored.steps, stored.seed),
            (512, 256, 8, -3)
        );
        assert_eq!(queue.state(id).unwrap(), Some(State::Queued));
        assert_eq!(queue.state(JobId::new(99)).unwrap(), None);
    }

    #[test]
    fn runs_one_job_at_a_time_in_order() {
        let scratch = Scratch::new("order");
        let mut queue = scratch.open();
        let first = queue.submit(&request("a")).unwrap();
        let second = queue.submit(&request("b")).unwrap();
        assert_eq!(queue.start_next().unwrap(), Some(first));
        assert_eq!(queue.start_next().unwrap(), None);
        queue
            .advance(first, State::Sampling { step: 2, total: 8 })
            .unwrap();
        assert_eq!(
            queue.state(first).unwrap(),
            Some(State::Sampling { step: 2, total: 8 })
        );
        queue.advance(first, State::Done).unwrap();
        assert_eq!(queue.start_next().unwrap(), Some(second));
    }

    #[test]
    fn enforces_the_same_rules_as_the_memory_queue() {
        let scratch = Scratch::new("rules");
        let mut queue = scratch.open();
        let id = queue.submit(&request("a")).unwrap();
        assert!(matches!(
            queue.advance(JobId::new(99), State::Cancelled),
            Err(Error::Queue(QueueError::UnknownJob))
        ));
        for refused in [State::Preflight, State::Done] {
            assert!(matches!(
                queue.advance(id, refused),
                Err(Error::Queue(QueueError::InvalidTransition { .. }))
            ));
        }
        queue.advance(id, State::Cancelled).unwrap();
        assert_eq!(queue.start_next().unwrap(), None);
    }

    #[test]
    fn an_interrupted_job_runs_first_after_a_restart() {
        let scratch = Scratch::new("recover");
        let mut queue = scratch.open();
        let first = queue.submit(&request("a")).unwrap();
        queue.submit(&request("b")).unwrap();
        queue.start_next().unwrap();
        queue.advance(first, State::Loading).unwrap();
        drop(queue);
        let mut queue = scratch.open();
        queue.recover().unwrap();
        assert_eq!(queue.state(first).unwrap(), Some(State::Queued));
        assert_eq!(queue.start_next().unwrap(), Some(first));
    }
}

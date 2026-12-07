//! A job queue that survives the application.

use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

use sanggar_core::job::{Request, State};
use sanggar_core::queue::{JobId, JobQueue, QueueError};

use crate::state::{decode, encode};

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

/// Where a row stands, so that the waiting and running jobs are found through an index.
const WAITING: u8 = 0;
const RUNNING: u8 = 1;
const FINISHED: u8 = 2;

const SCHEMA: &str = "
    PRAGMA journal_mode = WAL;
    PRAGMA synchronous = FULL;
    CREATE TABLE IF NOT EXISTS jobs (
        id     INTEGER PRIMARY KEY AUTOINCREMENT,
        phase  INTEGER NOT NULL,
        state  TEXT    NOT NULL,
        step   INTEGER,
        total  INTEGER,
        prompt TEXT    NOT NULL,
        width  INTEGER NOT NULL,
        height INTEGER NOT NULL,
        steps  INTEGER NOT NULL,
        seed   INTEGER NOT NULL
    );
    CREATE INDEX IF NOT EXISTS jobs_by_phase ON jobs (phase, id);
";

/// A job as the history shows it.
#[derive(Clone, Debug)]
pub struct Job {
    /// Identifier.
    pub id: JobId,
    /// Where it stands.
    pub state: State,
    /// What it was asked to do.
    pub request: Request,
    /// Seconds it took, once it reached an end after being started.
    pub seconds: Option<f64>,
}

/// Jobs kept in a SQLite file.
#[derive(Debug)]
pub struct SqliteQueue {
    db: Connection,
}

impl SqliteQueue {
    /// Opens or creates the database.
    ///
    /// # Complexity
    /// O(1) for an existing database.
    pub fn open(path: &Path) -> Result<Self, Error> {
        let db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.execute_batch(SCHEMA)?;
        Ok(Self { db })
    }

    /// Adds a job at the back.
    ///
    /// # Complexity
    /// O(log n) in the number of jobs.
    pub fn submit(&mut self, request: &Request) -> Result<JobId, Error> {
        let (state, ..) = encode(State::Queued);
        self.db.execute(
            "INSERT INTO jobs (phase, state, prompt, width, height, steps, seed)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                WAITING,
                state,
                request.prompt,
                request.width,
                request.height,
                request.steps,
                request.seed
            ],
        )?;
        let row = self.db.last_insert_rowid();
        u64::try_from(row)
            .map(JobId::new)
            .map_err(|_| Error::Corrupt(format!("row id {row}")))
    }

    /// What a job was asked to do.
    ///
    /// # Complexity
    /// O(log n) in the number of jobs.
    pub fn request(&self, id: JobId) -> Result<Option<Request>, Error> {
        let row = self
            .db
            .query_row(
                "SELECT prompt, width, height, steps, seed FROM jobs WHERE id = ?1",
                [key(id)?],
                |row| {
                    Ok(Request {
                        prompt: row.get(0)?,
                        width: row.get(1)?,
                        height: row.get(2)?,
                        steps: row.get(3)?,
                        seed: row.get(4)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }
}

impl SqliteQueue {
    /// The newest jobs first, at most `limit` of them.
    ///
    /// # Complexity
    /// O(k + log n) for k jobs returned out of n.
    pub fn recent(&self, _limit: u32) -> Result<Vec<Job>, Error> {
        Ok(Vec::new())
    }

    /// One job.
    ///
    /// # Complexity
    /// O(log n).
    pub fn job(&self, _id: JobId) -> Result<Option<Job>, Error> {
        Ok(None)
    }
}

impl JobQueue for SqliteQueue {
    type Error = Error;

    /// Reads one row.
    ///
    /// # Complexity
    /// O(log n).
    fn state(&self, id: JobId) -> Result<Option<State>, Error> {
        read_state(&self.db, id)
    }

    /// Picks the oldest waiting row through an index.
    ///
    /// # Complexity
    /// O(log n).
    fn start_next(&mut self) -> Result<Option<JobId>, Error> {
        // Immediate: no other writer may start a job between the check and the update.
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let running: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM jobs WHERE phase = ?1)",
            [RUNNING],
            |row| row.get(0),
        )?;
        if running {
            return Ok(None);
        }
        let next: Option<i64> = tx
            .query_row(
                "SELECT id FROM jobs WHERE phase = ?1 ORDER BY id LIMIT 1",
                [WAITING],
                |row| row.get(0),
            )
            .optional()?;
        let Some(row) = next else {
            return Ok(None);
        };
        let id = u64::try_from(row)
            .map(JobId::new)
            .map_err(|_| Error::Corrupt(format!("row id {row}")))?;
        write_state(&tx, id, RUNNING, State::Preflight)?;
        tx.commit()?;
        Ok(Some(id))
    }

    /// Updates one row.
    ///
    /// # Complexity
    /// O(log n).
    fn advance(&mut self, id: JobId, next: State) -> Result<(), Error> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let from = read_state(&tx, id)?.ok_or(Error::Queue(QueueError::UnknownJob))?;
        if next == State::Preflight || !from.can_become(next) {
            return Err(Error::Queue(QueueError::InvalidTransition {
                from,
                to: next,
            }));
        }
        let phase = if next.is_terminal() {
            FINISHED
        } else {
            RUNNING
        };
        write_state(&tx, id, phase, next)?;
        tx.commit()?;
        Ok(())
    }

    /// Puts the running row back in line.
    ///
    /// # Complexity
    /// O(log n).
    fn recover(&mut self) -> Result<(), Error> {
        let (state, ..) = encode(State::Queued);
        self.db.execute(
            "UPDATE jobs SET phase = ?1, state = ?2, step = NULL, total = NULL WHERE phase = ?3",
            params![WAITING, state, RUNNING],
        )?;
        Ok(())
    }
}

impl From<rusqlite::Error> for Error {
    /// Wraps a SQLite failure.
    ///
    /// # Complexity
    /// O(1).
    fn from(error: rusqlite::Error) -> Self {
        Error::Sql(error)
    }
}

/// The row id of a job.
///
/// # Complexity
/// O(1).
fn key(id: JobId) -> Result<i64, Error> {
    i64::try_from(id.get()).map_err(|_| Error::Queue(QueueError::UnknownJob))
}

/// Reads and decodes the state of a row.
///
/// # Complexity
/// O(log n).
fn read_state(db: &Connection, id: JobId) -> Result<Option<State>, Error> {
    let row: Option<(String, Option<u32>, Option<u32>)> = db
        .query_row(
            "SELECT state, step, total FROM jobs WHERE id = ?1",
            [key(id)?],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    row.map(|(name, step, total)| {
        decode(&name, step, total).ok_or(Error::Corrupt(format!("state `{name}`")))
    })
    .transpose()
}

/// Stores the state of a row.
///
/// # Complexity
/// O(log n).
fn write_state(db: &Connection, id: JobId, phase: u8, state: State) -> Result<(), Error> {
    let (name, step, total) = encode(state);
    db.execute(
        "UPDATE jobs SET phase = ?1, state = ?2, step = ?3, total = ?4 WHERE id = ?5",
        params![phase, name, step, total, key(id)?],
    )?;
    Ok(())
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

    #[test]
    fn lists_the_newest_jobs_first() {
        let db = Scratch::new("recent");
        let mut queue = db.open();
        let first = queue.submit(&request("a")).unwrap();
        let second = queue.submit(&request("a")).unwrap();
        let ids = |jobs: Vec<Job>| jobs.into_iter().map(|j| j.id).collect::<Vec<_>>();
        assert_eq!(ids(queue.recent(10).unwrap()), [second, first]);
        assert_eq!(ids(queue.recent(1).unwrap()), [second]);
        assert_eq!(queue.job(first).unwrap().unwrap().state, State::Queued);
        assert!(queue.job(JobId::new(99)).unwrap().is_none());
    }

    #[test]
    fn times_a_job_from_start_to_end() {
        let db = Scratch::new("timing");
        let mut queue = db.open();
        let id = queue.submit(&request("a")).unwrap();
        queue.start_next().unwrap();
        assert_eq!(queue.job(id).unwrap().unwrap().seconds, None);
        std::thread::sleep(Duration::from_millis(30));
        queue.advance(id, State::Done).unwrap();
        let seconds = queue.job(id).unwrap().unwrap().seconds.unwrap();
        assert!((0.02..5.0).contains(&seconds), "{seconds}");
    }

    /// Databases written by the first version have no time columns.
    #[test]
    fn upgrades_an_older_database() {
        let db = Scratch::new("upgrade");
        let path = db.0.join("jobs.db");
        let old = Connection::open(&path).unwrap();
        old.execute_batch(
            "CREATE TABLE jobs (id INTEGER PRIMARY KEY AUTOINCREMENT, phase INTEGER NOT NULL,
             state TEXT NOT NULL, step INTEGER, total INTEGER, prompt TEXT NOT NULL,
             width INTEGER NOT NULL, height INTEGER NOT NULL, steps INTEGER NOT NULL,
             seed INTEGER NOT NULL);
             INSERT INTO jobs (phase, state, prompt, width, height, steps, seed)
             VALUES (0, 'queued', 'old', 512, 512, 8, 1);",
        )
        .unwrap();
        drop(old);
        let mut queue = SqliteQueue::open(&path).unwrap();
        let id = queue.start_next().unwrap().unwrap();
        queue.advance(id, State::Done).unwrap();
        assert_eq!(queue.job(id).unwrap().unwrap().request.prompt, "old");
        drop(queue);
        SqliteQueue::open(&path).unwrap();
    }
}

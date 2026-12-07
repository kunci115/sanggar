//! First-in, first-out queue that runs one job at a time.

use std::collections::{BTreeMap, BTreeSet};

use crate::job::State;

/// Identifies a job; ids grow in submission order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct JobId(u64);

impl JobId {
    /// An id read back from storage.
    ///
    /// # Complexity
    /// O(1).
    pub fn new(value: u64) -> Self {
        Self(value)
    }

    /// The number behind the id.
    ///
    /// # Complexity
    /// O(1).
    pub fn get(self) -> u64 {
        self.0
    }
}

/// What running a job needs from a queue, wherever the queue lives.
pub trait JobQueue {
    /// Why an operation failed.
    type Error: std::fmt::Debug;
    /// The state of a job.
    ///
    /// # Complexity
    /// Implementations should be O(log n).
    fn state(&self, id: JobId) -> Result<Option<State>, Self::Error>;
    /// Moves the oldest waiting job to preflight, unless one is already running.
    ///
    /// # Complexity
    /// Implementations should be O(log n).
    fn start_next(&mut self) -> Result<Option<JobId>, Self::Error>;
    /// Moves a job to `next`; never into preflight.
    ///
    /// # Complexity
    /// Implementations should be O(log n).
    fn advance(&mut self, id: JobId, next: State) -> Result<(), Self::Error>;
    /// Puts the interrupted job back in line.
    ///
    /// # Complexity
    /// Implementations should be O(log n).
    fn recover(&mut self) -> Result<(), Self::Error>;
}

/// Why a queue operation was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueError {
    /// No job has this id.
    UnknownJob,
    /// The state machine forbids this move.
    InvalidTransition {
        /// Current state.
        from: State,
        /// Refused state.
        to: State,
    },
}

/// All jobs and their order.
///
/// `waiting` indexes the queued ids so that starting a job never scans the history.
#[derive(Debug, Default)]
pub struct Queue {
    jobs: BTreeMap<JobId, State>,
    waiting: BTreeSet<JobId>,
    running: Option<JobId>,
    next_id: u64,
}

impl Queue {
    /// Adds a job at the back.
    ///
    /// # Complexity
    /// O(log n) in the number of jobs.
    pub fn submit(&mut self) -> JobId {
        let id = JobId(self.next_id);
        self.next_id += 1;
        self.jobs.insert(id, State::Queued);
        self.waiting.insert(id);
        id
    }

    /// The state of a job.
    ///
    /// # Complexity
    /// O(log n) in the number of jobs.
    pub fn state(&self, id: JobId) -> Option<State> {
        self.jobs.get(&id).copied()
    }

    /// Moves the oldest waiting job to preflight, unless one is already running.
    ///
    /// # Complexity
    /// O(log n) in the number of jobs.
    pub fn start_next(&mut self) -> Option<JobId> {
        if self.running.is_some() {
            return None;
        }
        let id = self.waiting.pop_first()?;
        self.jobs.insert(id, State::Preflight);
        self.running = Some(id);
        Some(id)
    }

    /// Moves a job to `next`. Starting a job is left to [`Queue::start_next`].
    ///
    /// # Complexity
    /// O(log n) in the number of jobs.
    pub fn advance(&mut self, id: JobId, next: State) -> Result<(), QueueError> {
        let state = self.jobs.get_mut(&id).ok_or(QueueError::UnknownJob)?;
        if next == State::Preflight || !state.can_become(next) {
            return Err(QueueError::InvalidTransition {
                from: *state,
                to: next,
            });
        }
        *state = next;
        if next.is_terminal() {
            self.waiting.remove(&id);
            if self.running == Some(id) {
                self.running = None;
            }
        }
        Ok(())
    }

    /// Puts unfinished jobs back in line after the application or engine died.
    ///
    /// # Complexity
    /// O(log n): only the single running job can need it.
    pub fn recover(&mut self) {
        if let Some(id) = self.running.take() {
            self.jobs.insert(id, State::Queued);
            self.waiting.insert(id);
        }
    }
}

impl JobQueue for Queue {
    type Error = QueueError;

    /// See [`Queue::state`].
    ///
    /// # Complexity
    /// O(log n).
    fn state(&self, id: JobId) -> Result<Option<State>, QueueError> {
        Ok(Queue::state(self, id))
    }

    /// See [`Queue::start_next`].
    ///
    /// # Complexity
    /// O(log n).
    fn start_next(&mut self) -> Result<Option<JobId>, QueueError> {
        Ok(Queue::start_next(self))
    }

    /// See [`Queue::advance`].
    ///
    /// # Complexity
    /// O(log n).
    fn advance(&mut self, id: JobId, next: State) -> Result<(), QueueError> {
        Queue::advance(self, id, next)
    }

    /// See [`Queue::recover`].
    ///
    /// # Complexity
    /// O(log n).
    fn recover(&mut self) -> Result<(), QueueError> {
        Queue::recover(self);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue_of(count: usize) -> (Queue, Vec<JobId>) {
        let mut queue = Queue::default();
        let ids = (0..count).map(|_| queue.submit()).collect();
        (queue, ids)
    }

    #[test]
    fn new_jobs_wait() {
        let (queue, ids) = queue_of(2);
        assert_ne!(ids[0], ids[1]);
        assert_eq!(queue.state(ids[1]), Some(State::Queued));
    }

    #[test]
    fn runs_one_job_at_a_time_in_order() {
        let (mut queue, ids) = queue_of(2);
        assert_eq!(queue.start_next(), Some(ids[0]));
        assert_eq!(queue.state(ids[0]), Some(State::Preflight));
        assert_eq!(queue.start_next(), None);
        queue.advance(ids[0], State::Cancelled).unwrap();
        assert_eq!(queue.start_next(), Some(ids[1]));
    }

    #[test]
    fn a_cancelled_waiting_job_never_starts() {
        let (mut queue, ids) = queue_of(2);
        queue.advance(ids[0], State::Cancelled).unwrap();
        assert_eq!(queue.start_next(), Some(ids[1]));
    }

    #[test]
    fn refuses_unknown_jobs_and_forbidden_moves() {
        let (mut queue, ids) = queue_of(1);
        assert_eq!(
            queue.advance(JobId(99), State::Cancelled),
            Err(QueueError::UnknownJob)
        );
        let refused = QueueError::InvalidTransition {
            from: State::Queued,
            to: State::Done,
        };
        assert_eq!(queue.advance(ids[0], State::Done), Err(refused));
    }

    #[test]
    fn only_start_next_can_start_a_job() {
        let (mut queue, ids) = queue_of(2);
        assert!(queue.advance(ids[1], State::Preflight).is_err());
    }

    #[test]
    fn recovery_runs_the_interrupted_job_first() {
        let (mut queue, ids) = queue_of(2);
        queue.start_next();
        queue.advance(ids[0], State::Loading).unwrap();
        queue.recover();
        assert_eq!(queue.state(ids[0]), Some(State::Queued));
        assert_eq!(queue.start_next(), Some(ids[0]));
    }
}

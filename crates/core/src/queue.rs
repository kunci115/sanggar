//! First-in, first-out queue that runs one job at a time.

use crate::job::State;

/// Identifies a job; ids grow in submission order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct JobId(u64);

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
#[derive(Debug, Default)]
pub struct Queue {}

impl Queue {
    /// Adds a job at the back.
    ///
    /// # Complexity
    /// O(log n) in the number of jobs.
    pub fn submit(&mut self) -> JobId {
        JobId(0)
    }

    /// The state of a job.
    ///
    /// # Complexity
    /// O(log n) in the number of jobs.
    pub fn state(&self, _id: JobId) -> Option<State> {
        None
    }

    /// Moves the oldest waiting job to preflight, unless one is already running.
    ///
    /// # Complexity
    /// O(log n) in the number of jobs.
    pub fn start_next(&mut self) -> Option<JobId> {
        None
    }

    /// Moves a job to `next`. Starting a job is left to [`Queue::start_next`].
    ///
    /// # Complexity
    /// O(log n) in the number of jobs.
    pub fn advance(&mut self, _id: JobId, _next: State) -> Result<(), QueueError> {
        Ok(())
    }

    /// Puts unfinished jobs back in line after the application or engine died.
    ///
    /// # Complexity
    /// O(log n): only the single running job can need it.
    pub fn recover(&mut self) {}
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

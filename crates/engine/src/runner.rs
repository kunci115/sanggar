//! Takes one started job through the engine, surviving the engine's death.

pub use sanggar_core::job::Request;
use sanggar_core::job::{Failure, State};
use sanggar_core::queue::{JobId, JobQueue};

use crate::protocol::Report;

/// Why the engine could not answer.
#[derive(Debug, PartialEq, Eq)]
pub enum BackendError {
    /// Dead, unreachable, or it forgot the job.
    Unavailable(String),
    /// It refused the request.
    Rejected(String),
}

/// An engine that runs jobs.
pub trait Backend {
    /// Told which job comes next, before anything else.
    ///
    /// # Complexity
    /// O(1) calls.
    fn prepare(&mut self, _request: &Request) {}
    /// Frees the engine's memory.
    ///
    /// # Complexity
    /// O(1) calls.
    fn release(&mut self) {}
    /// Starts the engine if it is not running.
    ///
    /// # Complexity
    /// O(1) calls.
    fn ensure_running(&mut self) -> Result<(), BackendError>;
    /// Kills the engine and starts a fresh one.
    ///
    /// # Complexity
    /// O(1) calls.
    fn restart(&mut self) -> Result<(), BackendError>;
    /// Hands over a job and returns the engine's id for it; `frugal` asks to spare memory.
    ///
    /// # Complexity
    /// O(n) in the size of the request.
    fn submit(&mut self, request: &Request, frugal: bool) -> Result<String, BackendError>;
    /// Asks how a job is doing.
    ///
    /// # Complexity
    /// O(n) in the size of the answer.
    fn poll(&mut self, id: &str) -> Result<Report, BackendError>;
    /// Asks the engine to stop a job.
    ///
    /// # Complexity
    /// O(1) calls.
    fn cancel(&mut self, id: &str) -> Result<(), BackendError>;
}

/// What the runner needs from the application.
pub trait Host {
    /// Sees the job's state before each poll; returns `true` to cancel.
    ///
    /// # Complexity
    /// Implementations should be O(1).
    fn wants_cancel(&mut self, state: State) -> bool;
    /// Writes the finished images.
    ///
    /// # Complexity
    /// O(n) in the total image size.
    fn save(&mut self, images: &[Vec<u8>]) -> Result<(), String>;
    /// Waits between two polls.
    ///
    /// # Complexity
    /// O(1).
    fn pause(&mut self);
    /// Whether the application is closing: the job is then left unfinished, to be resumed.
    ///
    /// # Complexity
    /// Implementations should be O(1).
    fn quitting(&self) -> bool {
        false
    }
}

/// Why a run stopped before the job reached a terminal state.
enum Stop<E> {
    Engine(BackendError),
    Queue(E),
}

/// Runs the job returned by [`JobQueue::start_next`] until it reaches a terminal state.
///
/// A lost engine is restarted and the job resubmitted once. An error from the queue itself
/// is returned at once: continuing would lose track of the job.
///
/// # Complexity
/// O(p log n) for p polls and n jobs in the queue, plus the cost of the images.
pub fn run<Q: JobQueue>(
    queue: &mut Q,
    id: JobId,
    request: &Request,
    backend: &mut impl Backend,
    host: &mut impl Host,
) -> Result<State, Q::Error> {
    backend.prepare(request);
    let mut retried = false;
    loop {
        let started = match backend.ensure_running() {
            Ok(()) => attempt(queue, id, request, retried, backend, host),
            Err(error) => Err(Stop::Engine(error)),
        };
        let end = match started {
            Ok(end) => end,
            Err(Stop::Queue(error)) => return Err(error),
            Err(Stop::Engine(BackendError::Rejected(_))) => State::Failed(Failure::InvalidRequest),
            Err(Stop::Engine(BackendError::Unavailable(_))) if !retried => {
                retried = true;
                queue.recover()?;
                queue.start_next()?;
                match backend.restart() {
                    Ok(()) => continue,
                    Err(_) => State::Failed(Failure::EngineCrashed),
                }
            }
            Err(Stop::Engine(BackendError::Unavailable(_))) => {
                State::Failed(Failure::EngineCrashed)
            }
        };
        // Not terminal only when the application is closing: the job stays to be resumed.
        if end.is_terminal() {
            queue.advance(id, end)?;
        }
        return Ok(end);
    }
}

/// Polls in a row that may fail before the engine counts as lost.
const MISSED_POLLS: u32 = 3;

/// One submission, followed until the engine gives a final answer.
///
/// # Complexity
/// O(p log n) for p polls and n jobs in the queue.
fn attempt<Q: JobQueue>(
    queue: &mut Q,
    id: JobId,
    request: &Request,
    frugal: bool,
    backend: &mut impl Backend,
    host: &mut impl Host,
) -> Result<State, Stop<Q::Error>> {
    let job = backend.submit(request, frugal).map_err(Stop::Engine)?;
    let mut missed = 0;
    let mut cancel_sent = false;
    loop {
        let state = current(queue, id)?;
        if host.quitting() {
            return Ok(state);
        }
        if host.wants_cancel(state) && !cancel_sent {
            // A refused cancel is retried on the next turn.
            cancel_sent = backend.cancel(&job).is_ok();
        }
        match backend.poll(&job) {
            Ok(report) => {
                missed = 0;
                match report {
                    Report::Working(Some(next)) => follow(queue, id, next)?,
                    Report::Working(None) => {}
                    Report::Completed(images) => {
                        follow(queue, id, State::Saving)?;
                        return Ok(match host.save(&images) {
                            Ok(()) => State::Done,
                            Err(_) => State::Failed(Failure::Storage),
                        });
                    }
                    Report::Failed(failure) => return Ok(State::Failed(failure)),
                    Report::Cancelled => return Ok(State::Cancelled),
                }
            }
            Err(error) => {
                missed += 1;
                if missed == MISSED_POLLS {
                    return Err(Stop::Engine(error));
                }
            }
        }
        host.pause();
    }
}

/// The job's state; a job that vanished counts as cancelled.
///
/// # Complexity
/// O(log n) in the number of jobs.
fn current<Q: JobQueue>(queue: &Q, id: JobId) -> Result<State, Stop<Q::Error>> {
    let state = queue.state(id).map_err(Stop::Queue)?;
    Ok(state.unwrap_or(State::Cancelled))
}

/// Moves the job forward, ignoring a stage already passed (the VAE load after sampling).
///
/// # Complexity
/// O(log n) in the number of jobs.
fn follow<Q: JobQueue>(queue: &mut Q, id: JobId, next: State) -> Result<(), Stop<Q::Error>> {
    if current(queue, id)?.can_become(next) {
        queue.advance(id, next).map_err(Stop::Queue)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use sanggar_core::queue::Queue;

    use super::*;

    type Answer = Result<Report, BackendError>;

    #[derive(Default)]
    struct Fake {
        answers: VecDeque<Answer>,
        submits: usize,
        restarts: usize,
        cancels: usize,
        frugal: Vec<bool>,
        reject: bool,
    }

    impl Backend for Fake {
        fn ensure_running(&mut self) -> Result<(), BackendError> {
            Ok(())
        }
        fn restart(&mut self) -> Result<(), BackendError> {
            self.restarts += 1;
            Ok(())
        }
        fn submit(&mut self, _: &Request, frugal: bool) -> Result<String, BackendError> {
            self.frugal.push(frugal);
            self.submits += 1;
            if self.reject {
                return Err(BackendError::Rejected("bad".into()));
            }
            Ok(format!("job_{}", self.submits))
        }
        fn poll(&mut self, _: &str) -> Answer {
            self.answers
                .pop_front()
                .expect("the runner polled too often")
        }
        fn cancel(&mut self, _: &str) -> Result<(), BackendError> {
            self.cancels += 1;
            Ok(())
        }
    }

    #[derive(Default)]
    struct Recorder {
        seen: Vec<State>,
        saved: Vec<Vec<u8>>,
        cancel_at_step: Option<u32>,
        disk_full: bool,
        quit: bool,
    }

    impl Host for Recorder {
        fn wants_cancel(&mut self, state: State) -> bool {
            self.seen.push(state);
            matches!(state, State::Sampling { step, .. } if Some(step) >= self.cancel_at_step
                && self.cancel_at_step.is_some())
        }
        fn save(&mut self, images: &[Vec<u8>]) -> Result<(), String> {
            if self.disk_full {
                return Err("disk full".into());
            }
            self.saved = images.to_vec();
            Ok(())
        }
        fn pause(&mut self) {}
        fn quitting(&self) -> bool {
            self.quit
        }
    }

    fn working(state: State) -> Answer {
        Ok(Report::Working(Some(state)))
    }

    fn step(step: u32) -> Answer {
        working(State::Sampling { step, total: 8 })
    }

    fn done() -> Answer {
        Ok(Report::Completed(vec![vec![1]]))
    }

    fn lost() -> Answer {
        Err(BackendError::Unavailable("refused".into()))
    }

    fn drive(fake: &mut Fake, host: &mut Recorder) -> State {
        let mut queue = Queue::default();
        queue.submit();
        let id = queue.start_next().unwrap();
        let request = Request {
            prompt: "x".into(),
            width: 8,
            height: 8,
            steps: 8,
            seed: 1,
            init: None,
            loras: Vec::new(),
            frames: 1,
        };
        let state = run(&mut queue, id, &request, fake, host).unwrap();
        assert_eq!(queue.state(id), Some(state));
        state
    }

    fn fake(answers: impl IntoIterator<Item = Answer>) -> Fake {
        Fake {
            answers: answers.into_iter().collect(),
            ..Fake::default()
        }
    }

    #[test]
    fn saves_the_images_of_a_finished_job() {
        let mut engine = fake([
            working(State::Loading),
            step(1),
            working(State::Loading),
            done(),
        ]);
        let mut host = Recorder::default();
        assert_eq!(drive(&mut engine, &mut host), State::Done);
        assert_eq!(host.saved, [vec![1]]);
        // The late `loading` does not rewind the job.
        assert_eq!(
            host.seen.last(),
            Some(&State::Sampling { step: 1, total: 8 })
        );
    }

    #[test]
    fn resubmits_after_the_engine_dies() {
        let mut engine = fake([step(3), lost(), lost(), lost(), step(1), done()]);
        assert_eq!(drive(&mut engine, &mut Recorder::default()), State::Done);
        assert_eq!((engine.submits, engine.restarts), (2, 1));
        assert_eq!(engine.frugal, [false, true]);
    }

    #[test]
    fn a_single_missed_poll_does_not_kill_the_engine() {
        let mut engine = fake([step(1), lost(), lost(), step(2), lost(), done()]);
        assert_eq!(drive(&mut engine, &mut Recorder::default()), State::Done);
        assert_eq!((engine.submits, engine.restarts), (1, 0));
    }

    #[test]
    fn gives_up_when_the_engine_dies_twice() {
        let mut engine = fake([lost(), lost(), lost(), lost(), lost(), lost()]);
        let state = drive(&mut engine, &mut Recorder::default());
        assert_eq!(state, State::Failed(Failure::EngineCrashed));
        assert_eq!(engine.submits, 2);
    }

    #[test]
    fn cancels_once_and_waits_for_the_engine() {
        let mut engine = fake([step(2), step(3), step(4), Ok(Report::Cancelled)]);
        let mut host = Recorder {
            cancel_at_step: Some(2),
            ..Recorder::default()
        };
        assert_eq!(drive(&mut engine, &mut host), State::Cancelled);
        assert_eq!(engine.cancels, 1);
    }

    #[test]
    fn a_refused_request_is_not_retried() {
        let mut engine = Fake {
            reject: true,
            ..Fake::default()
        };
        let state = drive(&mut engine, &mut Recorder::default());
        assert_eq!(state, State::Failed(Failure::InvalidRequest));
        assert_eq!((engine.submits, engine.restarts), (1, 0));
    }

    #[test]
    fn a_failed_save_fails_the_job() {
        let mut host = Recorder {
            disk_full: true,
            ..Recorder::default()
        };
        let state = drive(&mut fake([done()]), &mut host);
        assert_eq!(state, State::Failed(Failure::Storage));
    }

    #[test]
    fn leaves_the_job_unfinished_when_the_application_is_closing() {
        let mut engine = fake([step(1), step(2), done()]);
        let mut host = Recorder {
            quit: true,
            ..Recorder::default()
        };
        let state = drive(&mut engine, &mut host);
        assert!(!state.is_terminal(), "{state:?}");
        assert_eq!(engine.cancels, 0);
    }
}

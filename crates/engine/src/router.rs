//! Three engines, one at a time: the machine cannot hold two models.

use sanggar_core::job::{Kind, Request};

use crate::protocol::Report;
use crate::runner::{Backend, BackendError};

/// Sends each kind of job to its own engine.
pub struct Router<B> {
    /// Engine for stills.
    pub still: B,
    /// Engine for videos.
    pub video: B,
    /// Engine that turns a picture into a video.
    pub animate: B,
    current: Option<Kind>,
}

impl<B: Backend> Router<B> {
    /// A router with no engine chosen yet.
    ///
    /// # Complexity
    /// O(1).
    pub fn new(still: B, video: B, animate: B) -> Self {
        Self {
            still,
            video,
            animate,
            current: None,
        }
    }

    /// The engine of the job at hand.
    ///
    /// # Complexity
    /// O(1).
    fn chosen(&mut self) -> &mut B {
        match self.current {
            Some(Kind::Video) => &mut self.video,
            Some(Kind::Animation) => &mut self.animate,
            Some(Kind::Still) | None => &mut self.still,
        }
    }
}

impl<B: Backend> Backend for Router<B> {
    /// Switches engines, freeing the others first.
    ///
    /// # Complexity
    /// O(1) calls.
    fn prepare(&mut self, request: &Request) {
        let kind = request.kind();
        if self.current != Some(kind) {
            for (other, engine) in [
                (Kind::Still, &mut self.still),
                (Kind::Video, &mut self.video),
                (Kind::Animation, &mut self.animate),
            ] {
                if other != kind {
                    engine.release();
                }
            }
            self.current = Some(kind);
        }
    }

    /// Frees every engine.
    ///
    /// # Complexity
    /// O(1) calls.
    fn release(&mut self) {
        self.still.release();
        self.video.release();
        self.animate.release();
    }

    /// Starts the chosen engine.
    ///
    /// # Complexity
    /// O(1) calls.
    fn ensure_running(&mut self) -> Result<(), BackendError> {
        self.chosen().ensure_running()
    }

    /// Restarts the chosen engine.
    ///
    /// # Complexity
    /// O(1) calls.
    fn restart(&mut self) -> Result<(), BackendError> {
        self.chosen().restart()
    }

    /// Submits to the chosen engine.
    ///
    /// # Complexity
    /// O(n) in the size of the request.
    fn submit(&mut self, request: &Request, frugal: bool) -> Result<String, BackendError> {
        self.chosen().submit(request, frugal)
    }

    /// Polls the chosen engine.
    ///
    /// # Complexity
    /// O(n) in the size of the answer.
    fn poll(&mut self, id: &str) -> Result<Report, BackendError> {
        self.chosen().poll(id)
    }

    /// Cancels on the chosen engine.
    ///
    /// # Complexity
    /// O(1) calls.
    fn cancel(&mut self, id: &str) -> Result<(), BackendError> {
        self.chosen().cancel(id)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    type Log = Rc<RefCell<Vec<String>>>;

    struct Named(&'static str, Log);

    impl Named {
        fn note(&self, what: &str) {
            self.1.borrow_mut().push(format!("{} {what}", self.0));
        }
    }

    impl Backend for Named {
        fn ensure_running(&mut self) -> Result<(), BackendError> {
            self.note("start");
            Ok(())
        }
        fn restart(&mut self) -> Result<(), BackendError> {
            Ok(())
        }
        fn submit(&mut self, _: &Request, _: bool) -> Result<String, BackendError> {
            self.note("submit");
            Ok("j".into())
        }
        fn poll(&mut self, _: &str) -> Result<Report, BackendError> {
            Ok(Report::Cancelled)
        }
        fn cancel(&mut self, _: &str) -> Result<(), BackendError> {
            Ok(())
        }
        fn release(&mut self) {
            self.note("release");
        }
    }

    fn run(router: &mut Router<Named>, frames: u32, pictured: bool) {
        let request = Request {
            prompt: "a".into(),
            width: 8,
            height: 8,
            steps: 1,
            seed: 0,
            init: pictured.then(|| sanggar_core::job::Init {
                image: "a.png".into(),
                mask: None,
                strength: 50,
            }),
            loras: Vec::new(),
            frames,
        };
        router.prepare(&request);
        router.ensure_running().unwrap();
        router.submit(&request, false).unwrap();
    }

    #[test]
    fn releases_one_engine_before_starting_another() {
        let log = Log::default();
        let named = |name| Named(name, log.clone());
        let mut router = Router::new(named("still"), named("video"), named("animate"));
        run(&mut router, 1, false);
        run(&mut router, 49, false);
        run(&mut router, 49, false);
        run(&mut router, 49, true);
        run(&mut router, 1, false);
        let calls = log.borrow().join(", ");
        assert_eq!(
            calls,
            "video release, animate release, still start, still submit, \
             still release, animate release, video start, video submit, \
             video start, video submit, \
             still release, video release, animate start, animate submit, \
             video release, animate release, still start, still submit"
        );
    }
}

//! Whose turn it is to use the memory. A machine of 16 GB holds one large model at a time: the
//! picture engine, the voice, the writing agent or the 3D program. Each takes a turn, and the
//! engine, which stays loaded between pictures, is released when somebody else needs the room.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// Who is using the memory and who is waiting for it.
#[derive(Debug, Default)]
struct State {
    doing: Option<&'static str>,
    engine_loaded: bool,
    waiting: u32,
}

/// The one room all large models share.
#[derive(Debug, Default)]
pub struct Room {
    state: Mutex<State>,
    changed: Condvar,
}

/// A turn; dropping it gives the room to the next.
pub struct Turn<'a>(&'a Room);

impl Drop for Turn<'_> {
    /// Ends the turn.
    ///
    /// # Complexity
    /// O(1).
    fn drop(&mut self) {
        self.0.state().doing = None;
        self.0.changed.notify_all();
    }
}

/// How often a waiting engine looks whether it should give up.
const LOOK: Duration = Duration::from_millis(100);

impl Room {
    /// The flags; a panic elsewhere does not make them unusable.
    ///
    /// # Complexity
    /// O(1).
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What is being done right now, in words for the person.
    ///
    /// # Complexity
    /// O(1).
    pub fn now(&self) -> Option<&'static str> {
        self.state().doing
    }

    /// A turn for anything but the picture engine. Waits until nothing else works and the
    /// engine has been released.
    ///
    /// # Complexity
    /// O(1), waiting for the turns before it.
    pub fn take(&self, doing: &'static str) -> Turn<'_> {
        let mut state = self.state();
        state.waiting += 1;
        while state.doing.is_some() || state.engine_loaded {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
        state.waiting -= 1;
        state.doing = Some(doing);
        Turn(self)
    }

    /// A turn for the picture engine. Others already waiting go first, and `release` frees
    /// the engine for them. `None` when `quitting` says so while waiting.
    ///
    /// # Complexity
    /// O(w) looks for a wait of w tenths of a second.
    pub fn engine(
        &self,
        doing: &'static str,
        mut release: impl FnMut(),
        quitting: impl Fn() -> bool,
    ) -> Option<Turn<'_>> {
        let mut state = self.state();
        while state.doing.is_some() || state.waiting > 0 {
            if quitting() {
                return None;
            }
            self.free(&mut state, &mut release);
            state = self
                .changed
                .wait_timeout(state, LOOK)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        state.doing = Some(doing);
        state.engine_loaded = true;
        Some(Turn(self))
    }

    /// Called by an idle engine: releases itself if somebody is waiting.
    ///
    /// # Complexity
    /// O(1).
    pub fn yield_engine(&self, mut release: impl FnMut()) {
        let mut state = self.state();
        self.free(&mut state, &mut release);
    }

    /// Releases a loaded, idle engine that is in the way.
    ///
    /// # Complexity
    /// O(1) calls.
    fn free(&self, state: &mut State, release: &mut dyn FnMut()) {
        if state.engine_loaded && state.waiting > 0 && state.doing.is_none() {
            release();
            state.engine_loaded = false;
            self.changed.notify_all();
        }
    }

    /// The engine process is gone, for instance because the studio is closing.
    ///
    /// # Complexity
    /// O(1).
    pub fn engine_gone(&self) {
        self.state().engine_loaded = false;
        self.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::thread;

    use super::*;

    #[test]
    fn a_loaded_engine_is_released_before_another_model_is_loaded() {
        let room = Arc::new(Room::default());
        drop(room.engine("Painting", || {}, || false));
        assert_eq!(room.now(), None);
        let released = AtomicU32::new(0);
        // Nobody waits: the engine stays loaded for the next picture.
        room.yield_engine(|| {
            released.fetch_add(1, Ordering::SeqCst);
        });
        assert_eq!(released.load(Ordering::SeqCst), 0);
        let other = Arc::clone(&room);
        let voice = thread::spawn(move || {
            let _turn = other.take("Speaking");
            other.now()
        });
        while !voice.is_finished() {
            room.yield_engine(|| {
                released.fetch_add(1, Ordering::SeqCst);
            });
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(voice.join().unwrap(), Some("Speaking"));
        assert_eq!(released.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn the_engine_waits_its_turn_and_gives_up_when_closing() {
        let room = Room::default();
        let turn = room.take("Writing");
        assert!(room.engine("Painting", || {}, || true).is_none());
        assert_eq!(room.now(), Some("Writing"));
        drop(turn);
        assert!(room.engine("Painting", || {}, || false).is_some());
        room.engine_gone();
        assert_eq!(room.take("Writing").0.now(), Some("Writing"));
    }
}

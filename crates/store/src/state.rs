//! A job state as three SQLite columns.

use sanggar_core::job::State;

/// The columns of a state: its name, and the steps while sampling.
///
/// # Complexity
/// O(1).
pub fn encode(_state: State) -> (&'static str, Option<u32>, Option<u32>) {
    ("", None, None)
}

/// The state behind the columns, or `None` when they make no sense.
///
/// # Complexity
/// O(n) in the length of the name.
pub fn decode(_name: &str, _step: Option<u32>, _total: Option<u32>) -> Option<State> {
    None
}

#[cfg(test)]
mod tests {
    use sanggar_core::job::Failure;

    use super::*;

    #[test]
    fn every_state_survives_the_round_trip() {
        use State::*;
        let states = [
            Queued,
            Preflight,
            Downloading,
            Loading,
            Encoding,
            Sampling { step: 3, total: 8 },
            Decoding,
            Saving,
            Done,
            Cancelled,
            Failed(Failure::EngineCrashed),
            Failed(Failure::OutOfMemory),
            Failed(Failure::InvalidRequest),
            Failed(Failure::Download),
            Failed(Failure::Storage),
        ];
        for state in states {
            let (name, step, total) = encode(state);
            assert_eq!(decode(name, step, total), Some(state), "{name}");
        }
    }

    #[test]
    fn rejects_nonsense() {
        assert_eq!(decode("flying", None, None), None);
        assert_eq!(decode("sampling", Some(1), None), None);
    }
}

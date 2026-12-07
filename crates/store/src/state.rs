//! A job state as three SQLite columns.

use sanggar_core::job::{Failure, State};

/// The columns of a state: its name, and the steps while sampling.
///
/// # Complexity
/// O(1).
pub fn encode(state: State) -> (&'static str, Option<u32>, Option<u32>) {
    let name = match state {
        State::Queued => "queued",
        State::Preflight => "preflight",
        State::Downloading => "downloading",
        State::Loading => "loading",
        State::Encoding => "encoding",
        State::Sampling { step, total } => return ("sampling", Some(step), Some(total)),
        State::Decoding => "decoding",
        State::Saving => "saving",
        State::Done => "done",
        State::Cancelled => "cancelled",
        State::Failed(Failure::EngineCrashed) => "failed:engine",
        State::Failed(Failure::OutOfMemory) => "failed:memory",
        State::Failed(Failure::InvalidRequest) => "failed:request",
        State::Failed(Failure::Download) => "failed:download",
        State::Failed(Failure::Storage) => "failed:storage",
    };
    (name, None, None)
}

/// The state behind the columns, or `None` when they make no sense.
///
/// # Complexity
/// O(n) in the length of the name.
pub fn decode(name: &str, step: Option<u32>, total: Option<u32>) -> Option<State> {
    Some(match name {
        "queued" => State::Queued,
        "preflight" => State::Preflight,
        "downloading" => State::Downloading,
        "loading" => State::Loading,
        "encoding" => State::Encoding,
        "sampling" => State::Sampling {
            step: step?,
            total: total?,
        },
        "decoding" => State::Decoding,
        "saving" => State::Saving,
        "done" => State::Done,
        "cancelled" => State::Cancelled,
        "failed:engine" => State::Failed(Failure::EngineCrashed),
        "failed:memory" => State::Failed(Failure::OutOfMemory),
        "failed:request" => State::Failed(Failure::InvalidRequest),
        "failed:download" => State::Failed(Failure::Download),
        "failed:storage" => State::Failed(Failure::Storage),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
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

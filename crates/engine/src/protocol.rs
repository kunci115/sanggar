//! The JSON `sd-server` answers with, translated to domain terms.

use sanggar_core::job::{Failure, State};

/// What the engine says about a job.
#[derive(Debug, PartialEq, Eq)]
pub enum Report {
    /// Still working; `None` when the engine's stage has no domain state.
    Working(Option<State>),
    /// Finished, with the encoded images.
    Completed(Vec<Vec<u8>>),
    /// Gave up.
    Failed(Failure),
    /// Stopped on request.
    Cancelled,
}

/// Reads the body of `GET /sdcpp/v1/jobs/{id}`.
///
/// # Complexity
/// O(n) in the length of the body, images included.
pub fn parse_report(_body: &str) -> Result<Report, String> {
    Ok(Report::Working(None))
}

/// Reads the job id out of the answer to a submission.
///
/// # Complexity
/// O(n) in the length of the body.
pub fn parse_job_id(_body: &str) -> Result<String, String> {
    Ok(String::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn working(stage: &str, completed: &str, total: &str) -> String {
        format!(
            r#"{{"status":"generating","result":null,"error":null,
            "progress":{{"stage":"{stage}","detail":"","completed":{completed},"total":{total}}}}}"#
        )
    }

    fn state_of(stage: &str) -> Report {
        parse_report(&working(stage, "null", "null")).unwrap()
    }

    #[test]
    fn maps_the_stages_seen_on_a_real_server() {
        let stages = [
            ("loading", State::Loading),
            ("conditioning", State::Encoding),
            ("vae_decode", State::Decoding),
            ("encoding", State::Saving),
        ];
        for (stage, state) in stages {
            assert_eq!(state_of(stage), Report::Working(Some(state)), "{stage}");
        }
    }

    #[test]
    fn maps_sampling_steps() {
        let report = parse_report(&working("sampling", "3", "8")).unwrap();
        let state = State::Sampling { step: 3, total: 8 };
        assert_eq!(report, Report::Working(Some(state)));
    }

    #[test]
    fn tolerates_stages_it_does_not_know() {
        for stage in ["executing", "waiting", "preparing", "something_new"] {
            assert_eq!(state_of(stage), Report::Working(None), "{stage}");
        }
        assert_eq!(state_of("sampling"), Report::Working(None));
    }

    #[test]
    fn decodes_finished_images() {
        let body = r#"{"status":"completed","error":null,
            "result":{"output_format":"png","images":[{"index":0,"b64_json":"aGk="}]}}"#;
        assert_eq!(
            parse_report(body),
            Ok(Report::Completed(vec![b"hi".to_vec()]))
        );
    }

    #[test]
    fn a_completion_without_images_is_an_error() {
        let body = r#"{"status":"completed","result":{"images":[]},"error":null}"#;
        assert!(parse_report(body).is_err());
    }

    #[test]
    fn reads_cancellation_and_failure() {
        let cancelled = r#"{"status":"cancelled","error":{"code":"cancelled","message":"x"}}"#;
        assert_eq!(parse_report(cancelled), Ok(Report::Cancelled));
        let failed = r#"{"status":"failed","error":{"code":"generation_failed","message":"x"}}"#;
        assert_eq!(
            parse_report(failed),
            Ok(Report::Failed(Failure::EngineCrashed))
        );
    }

    #[test]
    fn reads_the_submitted_job_id() {
        let body = r#"{"id":"job_1","kind":"img_gen","status":"queued"}"#;
        assert_eq!(parse_job_id(body), Ok("job_1".to_owned()));
        assert!(parse_job_id("{}").is_err());
        assert!(parse_report("not json").is_err());
    }
}

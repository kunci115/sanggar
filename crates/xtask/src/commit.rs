//! Commit message format and the test-first rule.

/// What a commit promises about the test suite.
#[derive(Debug, PartialEq, Eq)]
pub enum Kind {
    /// `test(red):` tests compile and fail.
    Red,
    /// `feat`, `fix`, `perf`: tests pass and the change is backed by a test.
    NeedsTest,
    /// Anything else: tests pass.
    Other,
}

/// Classifies the first line of a commit message.
///
/// # Complexity
/// O(n) in the length of the subject.
pub fn classify(_subject: &str) -> Result<Kind, String> {
    Ok(Kind::Other)
}

/// Whether a behaviour change is backed by a test.
///
/// # Complexity
/// O(n) in the length of the staged diff.
pub fn has_test_evidence(_previous_subject: &str, _staged_diff: &str) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_known_types() {
        assert_eq!(classify("test(red): queue order"), Ok(Kind::Red));
        assert_eq!(classify("feat(core): add queue"), Ok(Kind::NeedsTest));
        assert_eq!(classify("fix: off by one"), Ok(Kind::NeedsTest));
        assert_eq!(classify("perf: index jobs"), Ok(Kind::NeedsTest));
        assert_eq!(classify("docs: explain hooks"), Ok(Kind::Other));
    }

    #[test]
    fn rejects_unknown_or_malformed_subjects() {
        for subject in ["update stuff", "wip: x", "feat:", "feat:x", "feat(): x", "feat(A B): x"] {
            assert!(classify(subject).is_err(), "{subject}");
        }
    }

    #[test]
    fn rejects_long_subjects() {
        assert!(classify(&format!("docs: {}", "a".repeat(70))).is_err());
    }

    #[test]
    fn a_preceding_red_commit_is_evidence() {
        assert!(has_test_evidence("test(red): queue order", ""));
    }

    #[test]
    fn an_added_test_is_evidence() {
        assert!(has_test_evidence("docs: x", "+    #[test]\n+    fn a() {}"));
    }

    #[test]
    fn a_removed_or_untouched_test_is_not_evidence() {
        assert!(!has_test_evidence("docs: x", "-    #[test]\n     #[test]"));
    }
}

//! Every function must state its Big O cost in a `# Complexity` doc section.

/// Names of the functions in `source` that lack a complexity note.
///
/// # Complexity
/// O(n) in the length of `source`.
pub fn missing_complexity(_source: &str) -> Result<Vec<String>, syn::Error> {
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn missing(source: &str) -> Vec<String> {
        missing_complexity(source).unwrap()
    }

    #[test]
    fn reports_a_function_without_a_note() {
        assert_eq!(missing("fn a() {}"), ["a"]);
    }

    #[test]
    fn accepts_a_note_with_big_o() {
        assert!(missing("/// # Complexity\n/// O(1)\nfn a() {}").is_empty());
    }

    #[test]
    fn rejects_a_heading_without_big_o() {
        assert_eq!(missing("/// # Complexity\n/// fast\nfn a() {}"), ["a"]);
    }

    #[test]
    fn rejects_big_o_that_belongs_to_another_section() {
        let source = "/// # Complexity\n/// # Errors\n/// O(1)\nfn a() {}";
        assert_eq!(missing(source), ["a"]);
    }

    #[test]
    fn checks_methods_and_trait_declarations() {
        let source = "struct S; impl S { fn m(&self) {} } trait T { fn d(&self); }";
        assert_eq!(missing(source), ["m", "d"]);
    }

    #[test]
    fn skips_test_code() {
        let source = "#[cfg(test)] mod t { fn helper() {} } #[test] fn case() {}";
        assert!(missing(source).is_empty());
    }

    #[test]
    fn checks_code_that_is_only_excluded_from_tests() {
        assert_eq!(missing("#[cfg(not(test))] fn a() {}"), ["a"]);
    }

    #[test]
    fn fails_on_source_it_cannot_parse() {
        assert!(missing_complexity("fn (").is_err());
    }
}

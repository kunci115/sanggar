//! Every function must state its Big O cost in a `# Complexity` doc section.

use syn::visit::{self, Visit};
use syn::{Attribute, Expr, Lit, Meta};

/// Names of the functions in `source` that lack a complexity note.
///
/// # Complexity
/// O(n) in the length of `source`.
pub fn missing_complexity(source: &str) -> Result<Vec<String>, syn::Error> {
    let file = syn::parse_file(source)?;
    let mut checker = Checker::default();
    checker.visit_file(&file);
    Ok(checker.missing)
}

#[derive(Default)]
struct Checker {
    missing: Vec<String>,
}

impl Checker {
    /// Records `name` when its attributes neither document a cost nor mark a test.
    ///
    /// # Complexity
    /// O(a) in the total length of the attributes.
    fn check(&mut self, name: &syn::Ident, attrs: &[Attribute]) {
        if !is_test(attrs) && !documents_cost(attrs) {
            self.missing.push(name.to_string());
        }
    }
}

impl<'ast> Visit<'ast> for Checker {
    /// Skips `#[cfg(test)]` modules.
    ///
    /// # Complexity
    /// O(n) in the size of the module.
    fn visit_item_mod(&mut self, node: &'ast syn::ItemMod) {
        if !is_test(&node.attrs) {
            visit::visit_item_mod(self, node);
        }
    }

    /// Checks a free function.
    ///
    /// # Complexity
    /// O(n) in the size of the function.
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        self.check(&node.sig.ident, &node.attrs);
        visit::visit_item_fn(self, node);
    }

    /// Checks a method.
    ///
    /// # Complexity
    /// O(n) in the size of the method.
    fn visit_impl_item_fn(&mut self, node: &'ast syn::ImplItemFn) {
        self.check(&node.sig.ident, &node.attrs);
        visit::visit_impl_item_fn(self, node);
    }

    /// Checks a trait method.
    ///
    /// # Complexity
    /// O(n) in the size of the method.
    fn visit_trait_item_fn(&mut self, node: &'ast syn::TraitItemFn) {
        self.check(&node.sig.ident, &node.attrs);
        visit::visit_trait_item_fn(self, node);
    }
}

/// Whether the attributes are exactly `#[test]` or `#[cfg(test)]`.
///
/// # Complexity
/// O(a) in the number of attributes.
fn is_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("test")
            || (attr.path().is_ident("cfg")
                && attr
                    .parse_args::<syn::Ident>()
                    .is_ok_and(|ident| ident == "test"))
    })
}

/// Whether a `# Complexity` doc section contains `O(`.
///
/// # Complexity
/// O(d) in the length of the doc comment.
fn documents_cost(attrs: &[Attribute]) -> bool {
    let mut in_section = false;
    for line in attrs.iter().filter_map(doc_line) {
        let line = line.trim();
        if line.starts_with('#') {
            in_section = line == "# Complexity";
        } else if in_section && line.contains("O(") {
            return true;
        }
    }
    false
}

/// The text of one `///` line.
///
/// # Complexity
/// O(l) in the length of the line.
fn doc_line(attr: &Attribute) -> Option<String> {
    let Meta::NameValue(pair) = &attr.meta else {
        return None;
    };
    let Expr::Lit(expr) = &pair.value else {
        return None;
    };
    match &expr.lit {
        Lit::Str(text) if pair.path.is_ident("doc") => Some(text.value()),
        _ => None,
    }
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

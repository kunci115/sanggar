//! Numbers of a recipe that follow from others. A piece's recipe may name a few parameters
//! (`"params": {"inner_diameter": 16.5, "r": "=inner_diameter / 2"}`) and write any number as
//! a formula of them, a string that starts with `=` (`"=r + 0.75"`). Before the recipe is
//! cleaned every formula is worked out, so one ring is a ring of any size: change the
//! parameter and every number that hangs on it follows.
//!
//! A formula knows `+ - * /`, brackets, the names of the parameters before it and the
//! functions `sin`, `cos` (of degrees) and `sqrt`.

use std::collections::BTreeMap;

use serde_json::Value;

/// What a formula comes to. Not worked out yet.
///
/// # Complexity
/// O(1).
pub fn value(_formula: &str, _names: &BTreeMap<String, f64>) -> Result<f64, String> {
    Err(String::new())
}

/// The settings given on a command line. Not read yet.
///
/// # Complexity
/// O(1).
pub fn settings(_args: &[String]) -> Result<Vec<(String, f64)>, String> {
    Ok(Vec::new())
}

/// The recipe with every formula worked out. Not done yet: the recipe as it is.
///
/// # Complexity
/// O(v) for the v values copied.
pub fn resolved(raw: &Value, _set: &[(String, f64)]) -> Result<Value, String> {
    Ok(raw.clone())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The names `r = 8.25` and `top = 18`.
    ///
    /// # Complexity
    /// O(1).
    fn names() -> BTreeMap<String, f64> {
        [("r".to_owned(), 8.25), ("top".to_owned(), 18.0)].into()
    }

    #[test]
    fn a_formula_is_worked_out_as_it_would_be_on_paper() {
        let is = |formula: &str, wanted: f64| {
            let got = value(formula, &names());
            assert!(
                got.as_ref().is_ok_and(|got| (got - wanted).abs() < 1e-9),
                "{formula} gave {got:?}, not {wanted}"
            );
        };
        is("2 + 3 * 4", 14.0);
        is("(2 + 3) * 4", 20.0);
        is("10 - 4 - 3", 3.0);
        is("8 / 4 / 2", 1.0);
        is("-r + 0.25", -8.0);
        is("2 * -(1 + 1)", -4.0);
        is("r * 2 + 1.5", 18.0);
        is("top - r", 9.75);
        is(" ( r+.75 )*sin( 90 ) ", 9.0);
        is("cos(60) * 4", 2.0);
        is("sqrt(r * r)", 8.25);
    }

    #[test]
    fn a_formula_that_cannot_be_worked_out_says_why() {
        for (formula, why) in [
            ("width + 1", "width is not a parameter"),
            ("1 / 0", "does not come to a number"),
            ("sqrt(0 - 4)", "does not come to a number"),
            ("2 +", "ends too soon"),
            ("(2 + 3", "bracket is not closed"),
            ("2 3", "3 is not expected"),
            ("tan(4)", "no function tan"),
            ("1.2.3", "not a number"),
            ("2 $ 3", "$ is not expected"),
        ] {
            let got = value(formula, &names());
            assert!(
                got.as_ref()
                    .is_err_and(|e| e.contains(why) && e.contains(formula)),
                "{formula} gave {got:?}"
            );
        }
        let deep = format!("{}1{}", "(".repeat(60), ")".repeat(60));
        assert!(value(&deep, &names()).is_err_and(|e| e.contains("too deep")));
        let long = "1 + ".repeat(80) + "1";
        assert!(value(&long, &names()).is_err_and(|e| e.contains("too long")));
    }

    #[test]
    fn the_numbers_of_a_recipe_follow_its_parameters() {
        let raw = json!({"object": "ring",
            "params": {"inner": 16.5, "r": "=inner / 2", "cz": "=r + 1.5"},
            "parts": [{"id": "band", "shape": "sweep", "at": [0, 0, "=cz"],
                "path": [[0, "=r + 0.75", 0], [120, "=r + 0.75", 0]], "material": "gold"}]});
        let plain = resolved(&raw, &[]).unwrap_or_default();
        assert_eq!(
            plain["params"],
            json!({"inner": 16.5, "r": 8.25, "cz": 9.75})
        );
        assert_eq!(plain["parts"][0]["at"], json!([0, 0, 9.75]));
        assert_eq!(
            plain["parts"][0]["path"],
            json!([[0, 9.0, 0], [120, 9.0, 0]])
        );
        assert_eq!(plain["parts"][0]["id"], "band", "a word stays a word");
        let wide = resolved(&raw, &[("inner".to_owned(), 20.0)]).unwrap_or_default();
        assert_eq!(
            wide["params"],
            json!({"inner": 20.0, "r": 10.0, "cz": 11.5})
        );
        assert_eq!(wide["parts"][0]["path"][0][1], 10.75);
        // A parameter that follows from another can be set by itself too.
        let lifted = resolved(&raw, &[("cz".to_owned(), 30.0)]).unwrap_or_default();
        assert_eq!(lifted["parts"][0]["at"][2], 30.0);
        assert_eq!(lifted["parts"][0]["path"][0][1], 9.0);
        // A recipe without parameters is returned as it is.
        let bare = json!({"object": "box", "parts": [{"size": [1, 2, 3]}]});
        assert_eq!(resolved(&bare, &[]), Ok(bare));
    }

    #[test]
    fn a_setting_or_a_parameter_that_makes_no_sense_is_refused() {
        let raw = json!({"params": {"inner": 16.5, "r": "=inner / 2"}, "parts": []});
        let refused = |raw: &Value, set: &[(String, f64)], why: &str| {
            let got = resolved(raw, set);
            assert!(got.as_ref().is_err_and(|e| e.contains(why)), "{got:?}");
        };
        refused(
            &raw,
            &[("outer".to_owned(), 1.0)],
            "no parameter outer; it has: inner, r",
        );
        refused(
            &json!({"parts": []}),
            &[("inner".to_owned(), 1.0)],
            "has no parameters",
        );
        refused(
            &json!({"params": {"r": "=inner / 2", "inner": 16.5}}),
            &[],
            "inner is not a parameter named before it",
        );
        refused(&json!({"params": {"sin": 1}}), &[], "cannot be the name");
        refused(&json!({"params": {"2r": 1}}), &[], "cannot be the name");
        refused(
            &json!({"params": {"r": "eight"}}),
            &[],
            "not a number or a formula",
        );
        refused(
            &json!({"params": {"r": [8]}}),
            &[],
            "not a number or a formula",
        );
        refused(
            &json!({"params": {"r": 8}, "parts": [{"at": ["=r / 0", 0, 0]}]}),
            &[],
            "does not come to a number",
        );
    }

    #[test]
    fn settings_are_read_from_the_command_line() {
        let args =
            |words: &[&str]| -> Vec<String> { words.iter().map(|w| (*w).to_owned()).collect() };
        assert_eq!(
            settings(&args(&[
                "piece",
                "ring.json",
                "out",
                "--set",
                "inner_diameter=18",
                "--no-pictures",
                "--set",
                "stone = 6.5"
            ])),
            Ok(vec![
                ("inner_diameter".to_owned(), 18.0),
                ("stone".to_owned(), 6.5)
            ])
        );
        assert_eq!(
            settings(&args(&["piece", "ring.json", "out"])),
            Ok(Vec::new())
        );
        for bad in ["inner", "inner=wide", "=4", "inner=inf"] {
            assert!(
                settings(&args(&["--set", bad])).is_err_and(|e| e.contains(bad)),
                "{bad} was taken"
            );
        }
    }
}

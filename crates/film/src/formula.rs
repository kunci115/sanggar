//! Numbers of a recipe that follow from others. A piece's recipe may name a few parameters
//! (`"params": {"inner_diameter": 16.5, "r": "=inner_diameter / 2"}`) and write any number as
//! a formula of them, a string that starts with `=` (`"=r + 0.75"`). Before the recipe is
//! cleaned every formula is worked out, so one ring is a ring of any size: change the
//! parameter and every number that hangs on it follows.
//!
//! A formula knows `+ - * /`, brackets, the names of the parameters before it and the
//! functions `sin`, `cos` (of degrees), `sqrt`, `floor` and `round`.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

/// The longest formula that is read, in characters.
const LONGEST: usize = 200;
/// How deep brackets may be nested.
const DEEPEST: usize = 24;
/// The functions a formula may call; a parameter cannot take one of these names.
const FUNCTIONS: [&str; 5] = ["sin", "cos", "sqrt", "floor", "round"];

/// A formula being read: its characters, how far it has been read, and the known names.
struct Reader<'a> {
    text: Vec<char>,
    at: usize,
    names: &'a BTreeMap<String, f64>,
}

impl Reader<'_> {
    /// The next character that is not a space, without taking it.
    ///
    /// # Complexity
    /// O(s) for s spaces skipped.
    fn peek(&mut self) -> Option<char> {
        while self.text.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
        self.text.get(self.at).copied()
    }

    /// Takes the next character when it is `wanted`.
    ///
    /// # Complexity
    /// O(s) for s spaces skipped.
    fn took(&mut self, wanted: char) -> bool {
        let found = self.peek() == Some(wanted);
        if found {
            self.at += 1;
        }
        found
    }

    /// The run of characters from here that `fits`, taken.
    ///
    /// # Complexity
    /// O(w) for the w characters of the run.
    fn word(&mut self, fits: impl Fn(char) -> bool) -> String {
        let run: String = self
            .text
            .iter()
            .skip(self.at)
            .take_while(|&&c| fits(c))
            .collect();
        self.at += run.chars().count();
        run
    }

    /// Terms added and subtracted.
    ///
    /// # Complexity
    /// O(c) for the c characters read.
    fn sum(&mut self, depth: usize) -> Result<f64, String> {
        let mut total = self.product(depth)?;
        loop {
            if self.took('+') {
                total += self.product(depth)?;
            } else if self.took('-') {
                total -= self.product(depth)?;
            } else {
                return Ok(total);
            }
        }
    }

    /// Factors multiplied and divided.
    ///
    /// # Complexity
    /// O(c) for the c characters read.
    fn product(&mut self, depth: usize) -> Result<f64, String> {
        let mut total = self.factor(depth)?;
        loop {
            if self.took('*') {
                total *= self.factor(depth)?;
            } else if self.took('/') {
                total /= self.factor(depth)?;
            } else {
                return Ok(total);
            }
        }
    }

    /// A number, a name, a function of a bracket, a bracket, or one of these negated.
    ///
    /// # Complexity
    /// O(c + log p) for the c characters read and p parameters: a name is looked up in a
    /// `BTreeMap`.
    fn factor(&mut self, depth: usize) -> Result<f64, String> {
        if depth > DEEPEST {
            return Err("it is nested too deep".to_owned());
        }
        match self.peek() {
            Some('-') => {
                self.at += 1;
                Ok(-self.factor(depth + 1)?)
            }
            Some('(') => self.bracket(depth),
            Some(c) if c.is_ascii_digit() || c == '.' => {
                let digits = self.word(|c| c.is_ascii_digit() || c == '.');
                digits
                    .parse()
                    .map_err(|_| format!("{digits} is not a number"))
            }
            Some(c) if c.is_ascii_alphabetic() || c == '_' => {
                let name = self.word(|c| c.is_ascii_alphanumeric() || c == '_');
                if self.peek() == Some('(') {
                    let inner = self.bracket(depth)?;
                    return match name.as_str() {
                        "sin" => Ok(inner.to_radians().sin()),
                        "cos" => Ok(inner.to_radians().cos()),
                        "sqrt" => Ok(inner.sqrt()),
                        "floor" => Ok(inner.floor()),
                        "round" => Ok(inner.round()),
                        _ => Err(format!("there is no function {name}")),
                    };
                }
                self.names
                    .get(&name)
                    .copied()
                    .ok_or_else(|| format!("{name} is not a parameter named before it"))
            }
            Some(c) => Err(format!("{c} is not expected")),
            None => Err("it ends too soon".to_owned()),
        }
    }

    /// A sum in brackets.
    ///
    /// # Complexity
    /// O(c) for the c characters read.
    fn bracket(&mut self, depth: usize) -> Result<f64, String> {
        self.at += 1;
        let inner = self.sum(depth + 1)?;
        if self.took(')') {
            Ok(inner)
        } else {
            Err("a bracket is not closed".to_owned())
        }
    }
}

/// What a formula comes to, given the parameters it may name. The error says what is wrong
/// with it; a result that is not a number (a division by zero, the root of a negative) is
/// an error too.
///
/// # Complexity
/// O(c * log p) for c characters and p parameters.
pub fn value(formula: &str, names: &BTreeMap<String, f64>) -> Result<f64, String> {
    let wrong = |why: String| format!("the formula \"{formula}\" cannot be worked out: {why}");
    if formula.chars().count() > LONGEST {
        return Err(wrong("it is too long".to_owned()));
    }
    let mut reader = Reader {
        text: formula.chars().collect(),
        at: 0,
        names,
    };
    let result = reader.sum(0).map_err(wrong)?;
    match reader.peek() {
        Some(c) => Err(wrong(format!("{c} is not expected"))),
        None if result.is_finite() => Ok(result),
        None => Err(wrong("it does not come to a number".to_owned())),
    }
}

/// The settings given on a command line: every `--set name=number`, in order.
///
/// # Complexity
/// O(a) for a arguments.
pub fn settings(args: &[String]) -> Result<Vec<(String, f64)>, String> {
    args.iter()
        .zip(args.iter().skip(1))
        .filter(|(flag, _)| *flag == "--set")
        .map(|(_, pair)| {
            let read = pair
                .split_once('=')
                .and_then(|(name, number)| Some((name.trim(), number.trim().parse::<f64>().ok()?)))
                .filter(|(name, number)| !name.is_empty() && number.is_finite());
            read.map(|(name, number)| (name.to_owned(), number))
                .ok_or_else(|| format!("--set takes name=number, not \"{pair}\""))
        })
        .collect()
}

/// `value` with every formula in it worked out. A string that starts with `=` becomes its
/// number; any other string is left as it is.
///
/// # Complexity
/// O(v * c * log p) for v values, formulas of c characters and p parameters.
fn worked(value_in: &Value, names: &BTreeMap<String, f64>) -> Result<Value, String> {
    Ok(match value_in {
        Value::String(text) => match text.strip_prefix('=') {
            Some(formula) => Value::from(value(formula, names)?),
            None => value_in.clone(),
        },
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| worked(item, names))
                .collect::<Result<_, _>>()?,
        ),
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, field)| Ok((key.clone(), worked(field, names)?)))
                .collect::<Result<_, String>>()?,
        ),
        _ => value_in.clone(),
    })
}

/// The recipe with its parameters settled and every formula worked out to a number. The
/// parameters are read in the order they are written, so one may be a formula of those
/// before it; a setting in `set` takes the place of what the recipe says. `params` is left
/// in the result as plain numbers, for the record. A setting for a parameter the recipe does
/// not have is refused, and names them.
///
/// # Complexity
/// O((p + s) * log p + v * c * log p) for p parameters, s settings, v values in the recipe
/// and formulas of c characters.
pub fn resolved(raw: &Value, set: &[(String, f64)]) -> Result<Value, String> {
    let empty = Map::new();
    let params = raw
        .get("params")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    if let Some((name, _)) = set.iter().find(|(name, _)| !params.contains_key(name)) {
        let known: Vec<&str> = params.keys().map(String::as_str).collect();
        return Err(if known.is_empty() {
            format!("this recipe has no parameters, so {name} cannot be set")
        } else {
            format!(
                "this recipe has no parameter {name}; it has: {}",
                known.join(", ")
            )
        });
    }
    let chosen: BTreeMap<&str, f64> = set.iter().map(|(name, v)| (name.as_str(), *v)).collect();
    let mut names = BTreeMap::new();
    let mut settled = Map::new();
    for (name, given) in params {
        let plain = !name.is_empty()
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !name.starts_with(|c: char| c.is_ascii_digit())
            && !FUNCTIONS.contains(&name.as_str());
        if !plain {
            return Err(format!("\"{name}\" cannot be the name of a parameter"));
        }
        let number = match (chosen.get(name.as_str()), given) {
            (Some(&number), _) => number,
            (None, Value::String(text)) => match text.strip_prefix('=') {
                Some(formula) => value(formula, &names)?,
                None => return Err(format!("the parameter {name} is not a number or a formula")),
            },
            (None, other) => other
                .as_f64()
                .filter(|number| number.is_finite())
                .ok_or_else(|| format!("the parameter {name} is not a number or a formula"))?,
        };
        names.insert(name.clone(), number);
        settled.insert(name.clone(), Value::from(number));
    }
    let mut out = worked(raw, &names)?;
    if let (Some(fields), false) = (out.as_object_mut(), settled.is_empty()) {
        fields.insert("params".to_owned(), Value::Object(settled));
    }
    Ok(out)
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
        is("floor(7.9)", 7.0);
        is("round(7.5)", 8.0);
        is("floor(15.708 / 2) + 1", 8.0);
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

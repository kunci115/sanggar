//! Explainer videos drawn from code: what each template needs, when each line is shown and
//! how a moment of the film looks as an SVG.

/// How many lines and labels a template takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Needs {
    /// Fewest lines.
    pub fewest: usize,
    /// Most lines.
    pub most: usize,
    /// Labels drawn inside the picture.
    pub labels: usize,
}

/// What is drawn.
#[derive(Debug, Clone, Copy)]
pub struct Piece<'a> {
    /// `weight` or `number`.
    pub template: &'a str,
    /// What is said, one line for each beat.
    pub lines: &'a [String],
    /// The words inside the picture.
    pub labels: &'a [String],
}

/// What a template needs; `None` for a name that is no template.
///
/// # Complexity
/// O(1).
pub fn needs(_template: &str) -> Option<Needs> {
    None
}

/// When each line starts and ends if nobody speaks it.
///
/// # Complexity
/// O(n) in the length of the lines.
pub fn estimate_times(_lines: &[String]) -> Vec<(f64, f64)> {
    Vec::new()
}

/// How long the film of these times lasts.
///
/// # Complexity
/// O(n) lines.
pub fn length(_times: &[(f64, f64)]) -> f64 {
    0.0
}

/// A line cut into the groups shown one at a time.
///
/// # Complexity
/// O(n) in the length of the line.
pub fn chunks(_line: &str) -> Vec<String> {
    Vec::new()
}

/// The film at second `t`, 720 by 1280. `measure` gives the width of words at a size.
///
/// # Complexity
/// O(s) in the size of the piece.
pub fn frame(
    _piece: Piece<'_>,
    _times: &[(f64, f64)],
    _t: f64,
    _measure: &mut dyn FnMut(&str, f64) -> f64,
) -> String {
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(all: &[&str]) -> Vec<String> {
        all.iter().map(|w| (*w).to_owned()).collect()
    }

    fn draw(piece: Piece<'_>, times: &[(f64, f64)], t: f64) -> String {
        frame(piece, times, t, &mut |text, size| {
            text.chars().count() as f64 * size * 0.55
        })
    }

    #[test]
    fn each_template_says_what_it_needs() {
        let weight = Needs {
            fewest: 6,
            most: 6,
            labels: 5,
        };
        assert_eq!(needs("weight"), Some(weight));
        let number = Needs {
            fewest: 2,
            most: 8,
            labels: 1,
        };
        assert_eq!(needs("number"), Some(number));
        assert_eq!(needs("opera"), None);
    }

    #[test]
    fn unspoken_lines_follow_each_other_and_longer_ones_stay_longer() {
        let lines = words(&[
            "Short.",
            "A very much longer line that takes a while to read.",
        ]);
        let times = estimate_times(&lines);
        assert_eq!(times.len(), 2);
        let (first, second) = (times.first().copied(), times.last().copied());
        let (Some((a, b)), Some((c, d))) = (first, second) else {
            unreachable!("two times")
        };
        assert!(a > 0.0 && b > a && c > b && d - c > b - a);
        assert!(length(&times) > d);
    }

    #[test]
    fn captions_are_short_and_never_cross_punctuation() {
        assert_eq!(
            chunks("Beli karena temanmu punya? HP baru."),
            words(&["Beli karena", "temanmu punya?", "HP baru."])
        );
    }

    #[test]
    fn writing_without_spaces_is_cut_by_length() {
        let groups = chunks("他们的生活不是你的目标走你自己的路吧。好");
        assert!(groups.len() >= 3);
        assert!(groups.iter().all(|g| g.chars().count() <= 9), "{groups:?}");
        assert_eq!(groups.concat(), "他们的生活不是你的目标走你自己的路吧。好");
    }

    #[test]
    fn the_weight_film_shows_its_labels_as_they_fall_and_its_words_in_turn() {
        let lines = words(&["one?", "two.", "three.", "four.", "five.", "six?"]);
        let labels = words(&["PHONE", "BAG", "CAR", "ME", "THEM"]);
        let piece = Piece {
            template: "weight",
            lines: &lines,
            labels: &labels,
        };
        let times = estimate_times(&lines);
        let early = draw(piece, &times, 0.3);
        assert!(early.starts_with("<svg") && early.ends_with("</svg>"));
        assert!(early.contains(">one?<") && early.contains(">ME<") && !early.contains(">PHONE<"));
        let later = draw(piece, &times, times.get(2).map_or(0.0, |t| t.0 + 0.1));
        assert!(later.contains(">three.<") && later.contains(">PHONE<") && later.contains(">CAR<"));
    }

    #[test]
    fn the_picture_is_never_still() {
        let lines = words(&["one?", "two.", "three.", "four.", "five.", "six?"]);
        let labels = words(&["a", "b", "c", "d", "e"]);
        let piece = Piece {
            template: "weight",
            lines: &lines,
            labels: &labels,
        };
        let times = estimate_times(&lines);
        let end = length(&times);
        assert_ne!(
            draw(piece, &times, end - 0.5),
            draw(piece, &times, end - 0.1)
        );
    }

    #[test]
    fn the_number_film_shows_its_number_large() {
        let lines = words(&["Pay later this holiday.", "Many expect to pay late."]);
        let labels = words(&["38%"]);
        let piece = Piece {
            template: "number",
            lines: &lines,
            labels: &labels,
        };
        let times = estimate_times(&lines);
        let picture = draw(piece, &times, 1.5);
        assert!(picture.contains(">38%<"), "{picture}");
        assert_ne!(picture, draw(piece, &times, 1.8));
    }

    #[test]
    fn words_cannot_break_out_of_the_picture() {
        let lines = words(&["<b> & \"x\"", "two."]);
        let labels = words(&["</text><script>"]);
        let piece = Piece {
            template: "number",
            lines: &lines,
            labels: &labels,
        };
        let picture = draw(piece, &estimate_times(&lines), 0.4);
        assert!(!picture.contains("<script>") && !picture.contains("<b>"));
        assert!(picture.contains("&lt;b&gt; &amp;"));
    }
}

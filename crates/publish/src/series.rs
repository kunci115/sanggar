//! Stories in parts that follow one another.
//!
//! The agent writes one part at a time. What keeps the parts joined is the brief it is given:
//! the premise, what already happened, and where this part sits.

use serde::{Deserialize, Serialize};

/// Most parts in one series.
pub const PARTS: usize = 12;
/// Longest brief handed to the agent, in characters.
pub const BRIEF: usize = 3000;

/// One part of a series.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    /// Its title.
    pub title: String,
    /// What happens in it, in a sentence or two; written before it is made or taken from its lines.
    #[serde(default)]
    pub recap: String,
    /// The post that sends it, once there is one.
    #[serde(default)]
    pub post: Option<u32>,
    /// The explainer that holds its film, once made.
    #[serde(default)]
    pub explainer: Option<u32>,
}

/// A story told in parts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Series {
    /// Its number.
    pub id: u32,
    /// Its name.
    pub title: String,
    /// Who and where, and what the whole story is about.
    pub premise: String,
    /// The parts in order.
    pub parts: Vec<Part>,
    /// Seconds between parts.
    pub every: u64,
    /// When the first part goes public.
    pub first: u64,
}

/// Why a series cannot be accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused(pub String);

/// Checks a series.
///
/// # Complexity
/// O(p) for p parts.
pub fn check(series: &Series) -> Result<(), Refused> {
    if series.title.trim().is_empty() || series.premise.trim().is_empty() {
        return Err(Refused("a series needs a title and a premise".into()));
    }
    if series.parts.is_empty() || series.parts.len() > PARTS {
        return Err(Refused(format!("a series has 1 to {PARTS} parts")));
    }
    if series.parts.iter().any(|p| p.title.trim().is_empty()) {
        return Err(Refused("every part needs a title".into()));
    }
    if series.every < 3600 {
        return Err(Refused("parts go at least an hour apart".into()));
    }
    Ok(())
}

/// What to tell the agent so that part `index` (from 0) continues the story.
/// `facts` is text from references, or empty.
///
/// # Complexity
/// O(c) in the characters of the series and the facts; the result is at most [`BRIEF`] long.
pub fn brief(series: &Series, index: usize, facts: &str) -> String {
    let total = series.parts.len();
    let this = series.parts.get(index);
    let mut text = format!(
        "Series: {}\nStory: {}\n",
        series.title.trim(),
        series.premise.trim()
    );
    let earlier: Vec<String> = series
        .parts
        .iter()
        .take(index)
        .enumerate()
        .map(|(n, p)| format!("Part {} \"{}\": {}", n + 1, p.title.trim(), p.recap.trim()))
        .collect();
    if !earlier.is_empty() {
        text.push_str("Already told, do not repeat it:\n");
        text.push_str(&earlier.join("\n"));
        text.push('\n');
    }
    text.push_str(&format!("Now write part {} of {}", index + 1, total));
    if let Some(part) = this {
        text.push_str(&format!(" \"{}\"", part.title.trim()));
        if !part.recap.trim().is_empty() {
            text.push_str(&format!(", in which: {}", part.recap.trim()));
        }
    }
    text.push_str(".\nKeep the same people, places and tone as the parts before. ");
    text.push_str(if index == 0 {
        "Start by showing who and where. "
    } else {
        "Begin with one line that picks up where the last part stopped. "
    });
    text.push_str(if index + 1 >= total {
        "This is the last part: close the story."
    } else {
        "End on a question or a turn that makes people want the next part."
    });
    if !facts.trim().is_empty() {
        text.push_str("\nFacts you may use, and nothing else invented:\n");
        text.push_str(facts.trim());
    }
    clipped(&text, BRIEF)
}

/// `text` cut to `limit` characters, at a line end when it can be.
///
/// # Complexity
/// O(c) in the characters of `text`.
fn clipped(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let cut: String = text.chars().take(limit).collect();
    match cut.rfind('\n') {
        Some(at) if at > limit / 2 => cut.get(..at).unwrap_or(&cut).to_owned(),
        _ => cut,
    }
}

/// A recap of a film from its lines: the first words, short enough to carry along.
///
/// # Complexity
/// O(c) in the characters of the lines.
pub fn recap_of(lines: &[String]) -> String {
    let joined = lines
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    clipped(&joined, 240)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn series() -> Series {
        let part = |t: &str, r: &str| Part {
            title: t.into(),
            recap: r.into(),
            post: None,
            explainer: None,
        };
        Series {
            id: 1,
            title: "The Pit".into(),
            premise: "A surveyor finds gold under a village.".into(),
            parts: vec![
                part("Samples", "She drills and finds a trace."),
                part("The Vote", "The village argues."),
                part("The Dig", ""),
            ],
            every: 86_400,
            first: 0,
        }
    }

    #[test]
    fn the_first_part_has_no_past_and_the_last_closes() {
        let first = brief(&series(), 0, "");
        assert!(first.contains("part 1 of 3"));
        assert!(!first.contains("Already told"));
        assert!(first.contains("makes people want the next part"));
        let last = brief(&series(), 2, "");
        assert!(last.contains("close the story"));
    }

    #[test]
    fn a_later_part_carries_what_came_before_in_order() {
        let text = brief(&series(), 2, "");
        let a = text.find("She drills").unwrap_or(usize::MAX);
        let b = text.find("The village argues").unwrap_or(usize::MAX);
        assert!(a < b && b < text.len(), "{text}");
        assert!(text.contains("picks up where the last part stopped"));
        assert!(
            !text.contains("part 3 \"The Dig\", in which"),
            "no recap yet"
        );
    }

    #[test]
    fn facts_are_added_and_the_brief_stays_short() {
        let text = brief(&series(), 1, "Gold is soft.");
        assert!(text.contains("Gold is soft."));
        let long = brief(&series(), 1, &"fact. ".repeat(2000));
        assert!(long.chars().count() <= BRIEF);
    }

    #[test]
    fn a_series_is_checked() {
        assert!(check(&series()).is_ok());
        let mut s = series();
        s.every = 60;
        assert!(check(&s).is_err());
        let mut s = series();
        s.parts.clear();
        assert!(check(&s).is_err());
        let mut s = series();
        s.premise = " ".into();
        assert!(check(&s).is_err());
    }

    #[test]
    fn a_recap_is_the_first_words_of_the_lines() {
        let lines: Vec<String> = vec!["One.".into(), " ".into(), "Two.".into()];
        assert_eq!(recap_of(&lines), "One. Two.");
        assert!(recap_of(&["x".repeat(900)]).chars().count() <= 240);
    }
}

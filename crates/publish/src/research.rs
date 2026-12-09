//! References from Wikipedia, so a story can lean on facts instead of on what a model recalls.
//!
//! Only the search words leave the machine, and only when the person asks.

use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use crate::oauth::encode;

/// Most references returned.
pub const MOST: usize = 4;
/// Longest extract kept for each, in characters.
pub const EXTRACT: usize = 600;

/// One article's opening.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reference {
    /// The article's title.
    pub title: String,
    /// Where to read it.
    pub url: String,
    /// Its first paragraph, as plain text.
    pub extract: String,
}

/// Whether `lang` can be part of a Wikipedia host name.
///
/// # Complexity
/// O(l) in its length.
pub fn language_ok(lang: &str) -> bool {
    (2..=3).contains(&lang.len()) && lang.bytes().all(|b| b.is_ascii_lowercase())
}

/// The address that searches `lang`'s Wikipedia for `query`.
///
/// # Complexity
/// O(q) in the length of `query`.
pub fn url(query: &str, lang: &str) -> String {
    format!(
        "https://{lang}.wikipedia.org/w/api.php?action=query&generator=search&gsrsearch={}\
         &gsrlimit={MOST}&prop=extracts%7Cinfo&exintro=1&explaintext=1&exchars={EXTRACT}\
         &exlimit={MOST}&inprop=url&format=json&formatversion=2",
        encode(query)
    )
}

/// The articles in Wikipedia's answer, best match first.
///
/// # Complexity
/// O(n log n) for n articles.
pub fn parse(answer: &str) -> Vec<Reference> {
    let Ok(value) = serde_json::from_str::<Value>(answer) else {
        return Vec::new();
    };
    let mut found: Vec<(u64, Reference)> = value
        .pointer("/query/pages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|page| {
            let url = page.get("fullurl")?.as_str()?;
            let extract = page.get("extract")?.as_str()?.trim();
            // Only links to Wikipedia itself are passed on.
            let host = url.strip_prefix("https://")?.split('/').next()?;
            if !host.ends_with(".wikipedia.org") || extract.is_empty() {
                return None;
            }
            Some((
                page.get("index")
                    .and_then(Value::as_u64)
                    .unwrap_or(u64::MAX),
                Reference {
                    title: page.get("title")?.as_str()?.to_owned(),
                    url: url.to_owned(),
                    extract: extract.chars().take(EXTRACT).collect(),
                },
            ))
        })
        .collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, r)| r).take(MOST).collect()
}

/// Looks `query` up.
///
/// # Complexity
/// O(q + a) in the query and the answer; one request.
pub fn search(query: &str, lang: &str) -> Result<Vec<Reference>, String> {
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 200 {
        return Err("write 1 to 200 characters to look up".into());
    }
    if !language_ok(lang) {
        return Err("the language must be a code such as en or id".into());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .user_agent("Sanggar/0.1 (local studio)")
        .build()
        .into();
    let answer = agent
        .get(&url(query, lang))
        .call()
        .map_err(|e| format!("could not reach Wikipedia: {e}"))?
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("could not read the answer: {e}"))?;
    Ok(parse(&answer))
}

/// The references as text to give the agent, each with its source.
///
/// # Complexity
/// O(c) in the characters of the references.
pub fn facts(references: &[Reference]) -> String {
    references
        .iter()
        .map(|r| {
            format!(
                "- {} ({}): {}",
                r.title,
                r.url,
                r.extract.replace('\n', " ")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"{"query":{"pages":[
        {"title":"B","index":2,"fullurl":"https://en.wikipedia.org/wiki/B","extract":"Second.\nLine"},
        {"title":"A","index":1,"fullurl":"https://en.wikipedia.org/wiki/A","extract":"First."},
        {"title":"Evil","index":3,"fullurl":"https://evil.example/wiki/E","extract":"Nope."},
        {"title":"Empty","index":4,"fullurl":"https://en.wikipedia.org/wiki/E","extract":" "}
    ]}}"#;

    #[test]
    fn articles_come_best_first_and_only_from_wikipedia() {
        let found = parse(ANSWER);
        let titles: Vec<&str> = found.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(titles, vec!["A", "B"]);
        assert!(parse("not json").is_empty());
        assert!(parse("{}").is_empty());
    }

    #[test]
    fn facts_name_their_sources_on_one_line_each() {
        let text = facts(&parse(ANSWER));
        assert_eq!(text.lines().count(), 2);
        assert!(text.contains("(https://en.wikipedia.org/wiki/A): First."));
        assert!(text.contains("Second. Line"));
    }

    #[test]
    fn the_address_holds_only_the_words_asked() {
        let address = url("gold & ore", "id");
        assert!(address.starts_with("https://id.wikipedia.org/w/api.php?"));
        assert!(address.contains("gsrsearch=gold%20%26%20ore"));
    }

    #[test]
    fn bad_questions_are_refused_before_any_request() {
        assert!(search(" ", "en").is_err());
        assert!(search("gold", "en.evil.com/").is_err());
        assert!(search(&"x".repeat(201), "en").is_err());
        assert!(language_ok("id") && !language_ok("EN") && !language_ok("e"));
    }
}

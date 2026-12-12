//! Drawings made by the story writer: an agent's SVG is never trusted, so it is read element by
//! element, only a short list of shapes and attributes survives, and the result is written out
//! again from what was understood. Anything else rejects the whole drawing.

use std::fmt::Write as _;

/// The longest drawing read, in characters.
const MOST_CHARS: usize = 1500;

/// The most shapes in one drawing.
const MOST_SHAPES: usize = 24;

/// The deepest nesting of groups.
const MOST_DEPTH: usize = 3;

/// The shapes a drawing may use.
const TAGS: [&str; 8] = [
    "rect", "circle", "ellipse", "line", "polygon", "polyline", "path", "g",
];

/// Attributes whose value is one number in drawing units.
const NUMBERS: [&str; 11] = [
    "x", "y", "cx", "cy", "r", "rx", "ry", "x1", "y1", "x2", "y2",
];

/// Whether `text` is a plain decimal number within the box a drawing lives in.
///
/// # Complexity
/// O(n) in the length of the text.
fn number(text: &str) -> Option<f64> {
    let plain = !text.is_empty()
        && text.len() <= 8
        && text
            .chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == '-');
    let value: f64 = text.parse().ok().filter(|_| plain)?;
    (value.is_finite() && (-200.0..=400.0).contains(&value)).then_some(value)
}

/// Whether `text` is a colour a drawing may use: none, or a hex colour.
///
/// # Complexity
/// O(n) in the length of the text.
fn colour(text: &str) -> bool {
    text == "none"
        || text
            .strip_prefix('#')
            .is_some_and(|h| matches!(h.len(), 3 | 6) && h.chars().all(|c| c.is_ascii_hexdigit()))
}

/// The value of attribute `name` when it is allowed, else `None`.
///
/// # Complexity
/// O(n) in the length of the value.
fn value(name: &str, text: &str) -> Option<String> {
    match name {
        n if NUMBERS.contains(&n) => number(text).map(|v| format!("{v}")),
        "width" | "height" => number(text).filter(|v| *v >= 0.0).map(|v| format!("{v}")),
        "stroke-width" => number(text)
            .filter(|v| (0.0..=20.0).contains(v))
            .map(|v| format!("{v}")),
        "opacity" | "fill-opacity" | "stroke-opacity" => number(text)
            .filter(|v| (0.0..=1.0).contains(v))
            .map(|v| format!("{v}")),
        "fill" | "stroke" => colour(text).then(|| text.to_owned()),
        "stroke-linecap" => ["round", "butt", "square"]
            .contains(&text)
            .then(|| text.to_owned()),
        "stroke-linejoin" => ["round", "miter", "bevel"]
            .contains(&text)
            .then(|| text.to_owned()),
        "points" | "d" => (text.len() <= 600
            && text
                .chars()
                .all(|c| c.is_ascii_digit() || " .,-MmLlHhVvCcQqSsZz".contains(c)))
        .then(|| text.to_owned()),
        _ => None,
    }
}

/// The attributes in `text` as (name, value) pairs, or `None` when anything is not a plain
/// `name="value"` pair.
///
/// # Complexity
/// O(n) in the length of the text.
fn attributes(text: &str) -> Option<Vec<(String, String)>> {
    let mut rest = text.trim();
    let mut found = Vec::new();
    while !rest.is_empty() {
        let (name, after) = rest.split_once('=')?;
        let name = name.trim();
        let after = after.trim_start();
        let quote = after.chars().next().filter(|q| *q == '"' || *q == '\'')?;
        let inner = after.get(1..)?;
        let (raw, tail) = inner.split_once(quote)?;
        found.push((name.to_owned(), value(name, raw.trim())?));
        rest = tail.trim_start();
        if found.len() > 12 {
            return None;
        }
    }
    Some(found)
}

/// The drawing in `svg` rebuilt from the shapes and attributes it may have, or `None` when it
/// holds anything else: another element, text, a script, a link, a style, an entity or a
/// number out of range.
///
/// # Complexity
/// O(n) in the length of the drawing.
#[must_use]
pub fn sanitize(svg: &str) -> Option<String> {
    if svg.chars().count() > MOST_CHARS || svg.contains('&') {
        return None;
    }
    let mut out = String::new();
    let (mut shapes, mut depth) = (0, 0);
    let mut rest = svg.trim();
    while !rest.is_empty() {
        let inside = rest.strip_prefix('<')?;
        let (tag, tail) = inside.split_once('>')?;
        rest = tail.trim_start();
        if tag == "/g" {
            depth -= 1;
            if depth < 0 {
                return None;
            }
            out.push_str("</g>");
            continue;
        }
        let closed = tag.ends_with('/');
        let body = tag.strip_suffix('/').unwrap_or(tag).trim();
        let (name, attrs) = body.split_once(char::is_whitespace).unwrap_or((body, ""));
        if !TAGS.contains(&name) || (name == "g" && closed) {
            return None;
        }
        if name != "g" && !closed {
            return None;
        }
        shapes += 1;
        if shapes > MOST_SHAPES {
            return None;
        }
        let _ = write!(out, "<{name}");
        for (key, val) in attributes(attrs)? {
            let _ = write!(out, " {key}=\"{val}\"");
        }
        if name == "g" {
            depth += 1;
            if depth > MOST_DEPTH as i32 {
                return None;
            }
            out.push('>');
        } else {
            out.push_str("/>");
        }
    }
    (depth == 0 && shapes > 0).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_drawing_survives_and_is_written_out_again() {
        let good = r##"<g><ellipse cx="50" cy="60" rx="30" ry="18" fill="#8a5a34"/>
            <path d="M10,90 L50,20 L90,90 Z" fill="#a46d3e" stroke-width="3"/></g>"##;
        let clean = sanitize(good).unwrap_or_default();
        assert!(clean.starts_with("<g><ellipse cx=\"50\""), "{clean}");
        assert!(clean.contains("<path d=\"M10,90 L50,20 L90,90 Z\""));
        assert!(clean.ends_with("</g>"));
    }

    #[test]
    fn anything_that_could_run_or_load_is_refused() {
        for bad in [
            "<script>alert(1)</script>",
            r##"<rect width="10" height="10" onload="x()"/>"##,
            r##"<image href="http://evil/x.png" width="10"/>"##,
            r##"<rect width="10" height="10" style="fill:red"/>"##,
            r##"<rect width="10" height="10" fill="url(#a)"/>"##,
            r##"<circle r="1e9" cx="5" cy="5"/>"##,
            r##"<circle r="5" cx="5" cy="5"/>hello"##,
            r##"<text x="1" y="1"/>"##,
            r##"<rect width="10" height="10" fill="#fff"/><!-- x -->"##,
            r##"<rect width="10&#53;" height="10"/>"##,
            r##"<path d="M0,0 L1,1 alert" />"##,
            "<g><g><g><g><rect width=\"1\" height=\"1\"/></g></g></g></g>",
            "<g><rect width=\"1\" height=\"1\"/>",
            "",
        ] {
            assert_eq!(sanitize(bad), None, "{bad}");
        }
        let long = format!("<path d=\"{}\"/>", "M1,1 ".repeat(400));
        assert_eq!(sanitize(&long), None);
    }
}

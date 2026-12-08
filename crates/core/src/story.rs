//! A short film told in scenes: what each model is asked.

/// The looks a film can have: a name and the words that give it.
pub const LOOKS: [(&str, &str); 3] = [
    (
        "film",
        "Hand-painted anime movie art, clean line art, cel animation, vivid saturated colours, \
         glowing light, skies with only small clouds, not a photograph",
    ),
    (
        "tv",
        "2D Japanese TV anime screenshot, thick clean outlines, flat cel colours, hard two-tone \
         shadows, not a photograph",
    ),
    (
        "real",
        "Photorealistic action camera footage, natural light",
    ),
];

/// The words of the look `name`.
///
/// # Complexity
/// O(1): there are three.
pub fn look(name: &str) -> Option<&'static str> {
    LOOKS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, words)| *words)
}

/// What to draw for a scene: the look, what is in every scene, then what is seen in this one.
///
/// # Complexity
/// O(n) in the length of the texts.
pub fn picture_prompt(name: &str, always: &str, seen: &str) -> String {
    [look(name).unwrap_or_default(), always, seen]
        .into_iter()
        .map(|part| part.trim().trim_end_matches('.'))
        .filter(|part| !part.is_empty())
        .map(|part| format!("{part}."))
        .collect::<Vec<_>>()
        .join(" ")
}

/// How a drawn scene is to move; gently when nothing is said.
///
/// # Complexity
/// O(n) in the length of the texts.
pub fn motion_prompt(name: &str, seen: &str, moves: &str) -> String {
    let tidy = |text: &str| text.trim().trim_end_matches('.').to_owned();
    let moves = match tidy(moves) {
        given if given.is_empty() => "The scene comes alive with gentle movement".to_owned(),
        given => given,
    };
    let shot = if name == "real" {
        ""
    } else {
        " Anime film shot."
    };
    format!("{}. {moves}. Clean clear air.{shot}", tidy(seen))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_asked_with_the_look_and_what_never_changes() {
        let made = picture_prompt(
            "film",
            " a rider's handlebars ",
            "a bridge | riding under it",
        );
        assert!(made.starts_with("Hand-painted anime movie art"), "{made}");
        assert!(made.ends_with("a rider's handlebars. a bridge."), "{made}");
    }

    #[test]
    fn movement_is_what_was_said_or_else_gentle() {
        let said = motion_prompt("film", "a bridge", "riding under it.");
        assert!(said.starts_with("a bridge. riding under it."), "{said}");
        assert!(said.contains("Anime film shot"), "{said}");
        let quiet = motion_prompt("real", "a bridge", " ");
        assert!(quiet.contains("gentle"), "{quiet}");
        assert!(!quiet.contains("Anime"), "{quiet}");
    }

    #[test]
    fn only_the_three_looks_exist() {
        assert!(look("tv").is_some());
        assert!(look("oil painting").is_none());
    }
}

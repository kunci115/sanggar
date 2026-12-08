//! A short film told in scenes: what each model is asked.
//!
//! A scene is one line: what is seen, then optionally `|` and what moves.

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

/// What to draw for a scene: the look, what is in every scene, then this one.
///
/// # Complexity
/// O(n) in the length of the texts.
pub fn picture_prompt(_look: &str, _always: &str, _scene: &str) -> String {
    String::new()
}

/// How a drawn scene is to move.
///
/// # Complexity
/// O(n) in the length of the scene.
pub fn motion_prompt(_look: &str, _scene: &str) -> String {
    String::new()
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
        assert!(!made.contains("riding under it"), "{made}");
    }

    #[test]
    fn movement_is_what_follows_the_bar_or_else_gentle() {
        let said = motion_prompt("film", "a bridge | riding under it");
        assert!(said.starts_with("a bridge. riding under it."), "{said}");
        assert!(said.contains("Anime film shot"), "{said}");
        let quiet = motion_prompt("real", "a bridge");
        assert!(quiet.contains("gentle"), "{quiet}");
        assert!(!quiet.contains("Anime"), "{quiet}");
    }

    #[test]
    fn only_the_three_looks_exist() {
        assert!(look("tv").is_some());
        assert!(look("oil painting").is_none());
    }
}

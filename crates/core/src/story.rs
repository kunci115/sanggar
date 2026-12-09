//! A short film told in scenes: what each model is asked.

/// The looks a film can have: a name and the words that give it.
pub const LOOKS: [(&str, &str); 5] = [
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
        "retro",
        "Retro 1990s anime cel, bold ink lines, soft film grain, muted warm colours, not a \
         photograph",
    ),
    (
        "ink",
        "Flat 2D cartoon animation frame, thick bold black brush-ink outlines of varying weight, \
         short ink hatching, solid flat colour fills with no pencil or crayon texture, \
         exaggerated cartoon proportions and extreme expressions, deep cobalt-blue shadows against warm pink and \
         orange light, one strong colour key, dramatic camera angle, painted background, fine \
         film grain, not a photograph",
    ),
    (
        "real",
        "Photorealistic action camera footage, natural light",
    ),
];

/// The words of the look `name`.
///
/// # Complexity
/// O(1): there are five.
pub fn look(name: &str) -> Option<&'static str> {
    LOOKS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, words)| *words)
}

/// Narration cut into the 1 to 3 word captions of a short film, in order.
///
/// # Complexity
/// O(n) in the length of the text.
pub fn caption_chunks(text: &str) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    // Even chunks, never more than three words, never a lone word after a long run.
    let parts = words.len().div_ceil(3).max(1);
    let each = words.len().div_ceil(parts).max(1);
    words.chunks(each).map(|chunk| chunk.join(" ")).collect()
}

/// Words, in English and Indonesian, that bring vehicles into a scene.
const VEHICLES: &[&str] = &[
    "car",
    "cars",
    "bus",
    "buses",
    "truck",
    "trucks",
    "vehicle",
    "vehicles",
    "traffic",
    "motorcycles",
    "scooter",
    "scooters",
    "bikes",
    "train",
    "mobil",
    "bis",
    "truk",
    "kendaraan",
];

/// Words that bring people into a scene.
const PEOPLE: &[&str] = &[
    "person", "people", "man", "men", "woman", "women", "child", "children", "boy", "girl",
    "crowd", "driver", "vendor", "orang", "pria", "wanita", "anak", "penjual",
];

/// Whether any word of `text` is in `list`.
///
/// # Complexity
/// O(n m) for n words and a list of m: both are short.
fn mentions(text: &str, list: &[&str]) -> bool {
    text.to_lowercase()
        .split(|c: char| !c.is_alphabetic())
        .any(|word| list.contains(&word))
}

/// What to draw for a scene: the look, what is in every scene, then what is seen in this one.
///
/// With `alone`, a scene that mentions nobody is told to stay empty, since models like to add
/// riders and cars; and vehicles seen from a rider's own eyes are told to drive away.
///
/// # Complexity
/// O(n) in the length of the texts.
pub fn picture_prompt(name: &str, always: &str, seen: &str, alone: bool) -> String {
    let vehicles = mentions(seen, VEHICLES);
    let own_eyes = mentions(always, &["pov"]) || always.to_lowercase().contains("first-person");
    let rule = if alone && !vehicles && !mentions(seen, PEOPLE) {
        "No other people and no vehicles"
    } else if vehicles && own_eyes {
        "Every vehicle ahead drives away from the camera, seen from behind"
    } else {
        ""
    };
    [look(name).unwrap_or_default(), always, seen, rule]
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
pub fn motion_prompt(name: &str, seen: &str, moves: &str, camera: &str, alone: bool) -> String {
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
    let camera = match tidy(camera) {
        given if given.is_empty() => String::new(),
        given => format!(" {given}."),
    };
    let nobody = alone
        && !mentions(seen, VEHICLES)
        && !mentions(seen, PEOPLE)
        && !mentions(&moves, VEHICLES)
        && !mentions(&moves, PEOPLE);
    let rule = if nobody {
        " No other vehicles or people appear."
    } else {
        ""
    };
    format!(
        "{}. {moves}.{camera}{rule} Clean clear air.{shot}",
        tidy(seen)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_asked_with_the_look_and_what_never_changes() {
        let made = picture_prompt("film", " a rider's handlebars ", "a bridge.", false);
        assert!(made.starts_with("Hand-painted anime movie art"), "{made}");
        assert!(made.ends_with("a rider's handlebars. a bridge."), "{made}");
    }

    #[test]
    fn the_ink_look_does_not_ask_for_skin_so_animal_casts_stay_animals() {
        let ink = picture_prompt("ink", "a mouse and a lion", "a jungle", false);
        assert!(!ink.contains("skin") && !ink.contains("faces"), "{ink}");
    }

    #[test]
    fn an_ink_scene_of_animals_never_says_faces_or_people() {
        let made = picture_prompt("ink", "a mouse and a lion", "a jungle", false);
        assert!(
            !made.contains("people") && !made.contains("faces"),
            "{made}"
        );
    }

    #[test]
    fn the_ink_look_names_no_human_features_so_it_suits_animals_as_well() {
        // Tried: "huge heads, large noses, pink blush" made a painter put giant girls into a
        // story of a mouse-deer and crocodiles; without them the same scene had only animals.
        let ink = picture_prompt("ink", "", "a kancil by a river", false);
        for human in ["heads", "noses", "blush", "skin", "faces"] {
            assert!(!ink.contains(human), "{human}: {ink}");
        }
        assert!(ink.contains("brush-ink outlines"));
    }

    #[test]
    fn nobody_is_invited_into_a_scene_that_mentions_nobody() {
        let empty = picture_prompt("real", "", "a quiet road under a bridge", true);
        assert!(
            empty.ends_with("No other people and no vehicles."),
            "{empty}"
        );
        for busy in [
            "a blue bus ahead",
            "an old woman at a stall",
            "orang di pasar",
        ] {
            let made = picture_prompt("real", "", busy, true);
            assert!(!made.contains("No other people"), "{made}");
        }
    }

    #[test]
    fn vehicles_seen_from_the_riders_eyes_drive_away() {
        let made = picture_prompt(
            "film",
            "First-person view from a rider",
            "a bus ahead",
            true,
        );
        assert!(made.ends_with("seen from behind."), "{made}");
        let side = picture_prompt("film", "", "a bus at a stop", true);
        assert!(!side.contains("seen from behind"), "{side}");
    }

    #[test]
    fn nothing_drives_into_a_shot_that_has_no_vehicle() {
        let empty = motion_prompt("film", "a coffee stall", "pulling over", "", true);
        assert!(
            empty.contains("No other vehicles or people appear."),
            "{empty}"
        );
        let busy = motion_prompt("film", "a bus ahead", "", "", true);
        assert!(!busy.contains("appear"), "{busy}");
    }

    #[test]
    fn movement_is_what_was_said_or_else_gentle() {
        let said = motion_prompt(
            "film",
            "a bridge",
            "riding under it.",
            "The camera rides on",
            false,
        );
        assert!(
            said.starts_with("a bridge. riding under it. The camera rides on."),
            "{said}"
        );
        assert!(said.contains("Anime film shot"), "{said}");
        let quiet = motion_prompt("real", "a bridge", " ", "", false);
        assert!(quiet.contains("gentle"), "{quiet}");
        assert!(!quiet.contains("Anime"), "{quiet}");
    }

    #[test]
    fn only_the_five_looks_exist() {
        assert!(look("tv").is_some());
        assert!(look("ink").is_some());
        assert!(look("retro").is_some());
        assert!(look("oil painting").is_none());
    }

    #[test]
    fn the_ink_look_asks_for_brush_lines_and_flat_fills_never_a_photograph() {
        let made = picture_prompt("ink", "", "a sailor on a raft", false);
        for word in [
            "brush-ink outlines",
            "flat colour",
            "cobalt-blue",
            "not a photograph",
        ] {
            assert!(made.contains(word), "{made}");
        }
    }

    #[test]
    fn narration_becomes_even_captions_of_at_most_three_words() {
        assert_eq!(
            caption_chunks("And in 1903 it flew"),
            ["And in 1903", "it flew"]
        );
        assert_eq!(caption_chunks("It flew."), ["It flew."]);
        assert!(caption_chunks("  ").is_empty());
        let long = caption_chunks("one two three four five six seven eight nine ten");
        assert!(long.iter().all(|c| c.split(' ').count() <= 3), "{long:?}");
        assert_eq!(
            long.join(" "),
            "one two three four five six seven eight nine ten"
        );
    }
}

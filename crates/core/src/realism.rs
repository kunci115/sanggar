//! Rules of the real world, added to what is asked of a video.
//!
//! A video model does not know that towers stand still or that a bus does not drive backwards.
//! Saying so in the prompt steers it; it cannot guarantee it.

use std::collections::BTreeSet;

/// Said of every video, and the mark that the rules are already there.
const FIXED: &str = "Buildings, roads, rocks and other fixed things stay completely still and \
                     keep their shape.";

/// A rule and the words that call for it, in English and Indonesian.
const RULES: [(&[&str], &str); 3] = [
    (
        &[
            "car",
            "cars",
            "bus",
            "truck",
            "vehicle",
            "vehicles",
            "traffic",
            "motorcycle",
            "motorbike",
            "scooter",
            "bike",
            "ride",
            "riding",
            "drive",
            "driving",
            "road",
            "mobil",
            "motor",
            "bis",
            "truk",
            "kendaraan",
            "jalanan",
        ],
        "Vehicles move only forward, in the direction they face, with their wheels on the road.",
    ),
    (
        &[
            "person",
            "people",
            "man",
            "woman",
            "girl",
            "boy",
            "she",
            "he",
            "face",
            "child",
            "rider",
            "walking",
            "walks",
            "orang",
            "pria",
            "wanita",
            "perempuan",
            "gadis",
            "cewek",
            "cowok",
            "anak",
            "berjalan",
        ],
        "People walk forward with their feet on the ground and keep the same body and face. \
         Their eyes stay open, sharp and focused, both looking the same way, and they blink naturally.",
    ),
    (
        &[
            "water",
            "river",
            "sea",
            "ocean",
            "lake",
            "rain",
            "waterfall",
            "hujan",
            "sungai",
            "laut",
            "danau",
        ],
        "Water flows downhill and rain falls downward.",
    ),
];

/// Words that mean there is wind, and words that name what wind would move.
const WIND: [&str; 6] = ["wind", "windy", "breeze", "storm", "angin", "badai"];
const PLANTS: [&str; 8] = [
    "tree", "trees", "leaves", "grass", "garden", "forest", "pohon", "daun",
];

/// `prompt` followed by the rules that bear on what it mentions. Asking twice changes nothing.
///
/// # Complexity
/// O(n) in the length of the prompt: each of its words is looked up in a few short lists.
pub fn grounded(prompt: &str) -> String {
    if prompt.contains(FIXED) {
        return prompt.to_owned();
    }
    let lower = prompt.to_lowercase();
    let words: BTreeSet<&str> = lower.split(|c: char| !c.is_alphabetic()).collect();
    let mentions = |list: &[&str]| list.iter().any(|word| words.contains(word));
    let mut made = format!("{prompt} {FIXED}");
    for (calls, rule) in RULES {
        if mentions(calls) {
            made.push(' ');
            made.push_str(rule);
        }
    }
    // Wind moves what is loose; without it, plants barely stir.
    if mentions(&WIND) {
        made.push_str(" Leaves, grass and loose cloth sway with the same wind.");
    } else if mentions(&PLANTS) {
        made.push_str(" Trees stay rooted; their leaves move only very slightly.");
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_things_are_always_told_to_stay_put() {
        let made = grounded("a quiet garden");
        assert!(made.starts_with("a quiet garden"), "{made}");
        assert!(made.contains("Buildings, roads, rocks"), "{made}");
    }

    #[test]
    fn only_the_rules_that_bear_on_the_words_are_added() {
        let road = grounded("A bus on the road");
        assert!(road.contains("Vehicles move only forward"), "{road}");
        assert!(!road.contains("People"), "{road}");
        assert!(!road.contains("wind"), "{road}");
        let walk = grounded("seorang wanita berjalan");
        assert!(walk.contains("People walk forward"), "{walk}");
        assert!(!walk.contains("Vehicles"), "{walk}");
    }

    #[test]
    fn anyone_in_the_picture_keeps_both_eyes_open_and_focused() {
        for words in [
            "a girl on a bench",
            "she chews gum",
            "perempuan duduk",
            "close face",
        ] {
            assert!(grounded(words).contains("eyes stay open"), "{words}");
        }
        assert!(!grounded("a quiet garden").contains("eyes"));
    }

    #[test]
    fn wind_moves_the_trees_and_calm_leaves_them() {
        let windy = grounded("Strong wind over the trees");
        assert!(windy.contains("sway with the same wind"), "{windy}");
        let calm = grounded("trees beside a lake");
        assert!(calm.contains("Trees stay rooted"), "{calm}");
        assert!(calm.contains("Water flows"), "{calm}");
        assert!(grounded("ada angin di pantai").contains("sway with the same wind"));
    }

    #[test]
    fn words_inside_other_words_do_not_count() {
        // `scarf` holds `car`, and `window` holds `wind`.
        let made = grounded("a scarf by the window");
        assert!(!made.contains("Vehicles"), "{made}");
        assert!(!made.contains("wind."), "{made}");
    }

    #[test]
    fn asking_twice_adds_nothing_more() {
        let once = grounded("a car in the rain");
        assert_eq!(grounded(&once), once);
    }
}

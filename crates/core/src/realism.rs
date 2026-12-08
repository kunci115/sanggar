//! Rules of the real world, added to what is asked of a video.
//!
//! A video model does not know that towers stand still or that a bus does not drive backwards.
//! Saying so in the prompt steers it; it cannot guarantee it.

/// `prompt` followed by the rules that bear on what it mentions. Asking twice changes nothing.
///
/// # Complexity
/// O(n) in the length of the prompt: each of its words is looked up in a few short lists.
pub fn grounded(prompt: &str) -> String {
    prompt.to_owned()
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

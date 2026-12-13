//! Story to beats. A beat is at most six words, the same unit as one subtitle, so what is
//! said, what is shown and what is tested line up.

/// The most words one beat may hold.
pub const MAX_WORDS: usize = 6;

/// `words` cut into even parts of at most `limit` words, each joined by spaces.
///
/// # Complexity
/// O(w) for w words.
fn pieces(words: &[&str], limit: usize) -> Vec<String> {
    if words.is_empty() {
        return Vec::new();
    }
    if words.len() <= limit {
        return vec![words.join(" ")];
    }
    let parts = words.len().div_ceil(limit);
    let size = words.len().div_ceil(parts);
    words.chunks(size).map(|c| c.join(" ")).collect()
}

/// Breaks `text` after sentence ends and commas, then evenly, so no beat has more than
/// `limit` words (at least one).
///
/// # Complexity
/// O(w) for w words in `text`.
pub fn split_beats(text: &str, limit: usize) -> Vec<String> {
    let limit = limit.max(1);
    let mut out = Vec::new();
    let mut part: Vec<&str> = Vec::new();
    for word in text.split_whitespace() {
        part.push(word);
        if word.ends_with(['.', '!', '?', ',', ';', ':']) {
            out.extend(pieces(&part, limit));
            part.clear();
        }
    }
    out.extend(pieces(&part, limit));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_beat_is_longer_than_the_limit() {
        let long = "Konstruksi direncanakan dimulai sekitar tahun dua ribu dua puluh enam, tetapi kabar terbarunya belum terkonfirmasi.";
        for text in [long, "Ini masih rencana.", "a b c d e f g h i j k l m"] {
            for beat in split_beats(text, MAX_WORDS) {
                assert!(beat.split(' ').count() <= MAX_WORDS, "{beat}");
            }
        }
    }

    #[test]
    fn breaks_at_commas_and_sentence_ends_and_keeps_every_word() {
        let beats = split_beats("Satu dua, tiga empat. Lima!", 6);
        assert_eq!(beats, ["Satu dua,", "tiga empat.", "Lima!"]);
        let all = split_beats("a b c d e f g h i j k l m", 6).join(" ");
        assert_eq!(all, "a b c d e f g h i j k l m");
    }

    #[test]
    fn long_runs_are_cut_evenly_not_one_long_and_one_stub() {
        assert_eq!(split_beats("a b c d e f g", 6), ["a b c d", "e f g"]);
    }
}

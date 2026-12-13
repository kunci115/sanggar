//! Story to beats. A beat is at most six words, the same unit as one subtitle, so what is
//! said, what is shown and what is tested line up.

/// The most words one beat may hold.
pub const MAX_WORDS: usize = 6;

/// Words a beat should not end on: the phrase they open continues in the next beat.
const OPENERS: &[&str] = &[
    "ke", "di", "dari", "yang", "dan", "atau", "dengan", "untuk", "pada", "supaya", "agar",
    "karena", "bisa", "akan", "adalah", "sampai", "dalam", "oleh", "juga", "serta", "tetapi",
    "tapi", "kalau", "bila", "jika", "saat", "ketika", "sebagai", "bagi", "antara", "ini", "itu",
    "kali", "masih", "belum", "tidak", "bukan", "sudah", "telah", "lebih", "sangat", "kita",
    "para", "se",
];

/// Whether a beat may end on this word.
///
/// # Complexity
/// O(k) for the k opener words.
fn may_end_on(word: &str) -> bool {
    let bare = word
        .trim_end_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    word.ends_with(['.', '!', '?', ',', ';', ':']) || !OPENERS.contains(&bare.as_str())
}

/// `words` cut into as few parts as the limit allows, of near-even size, each boundary moved
/// up to two words so no part ends on a word that opens a phrase ("ke", "yang", "dan"...).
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
    let mut cuts: Vec<usize> = Vec::new();
    let mut start = 0;
    for left in (1..parts).rev() {
        let even = (start + size).min(words.len() - left);
        let fits = |c: usize| {
            c > start
                && c - start <= limit
                && words.len() - c <= left * limit
                && words.len() - c >= left
        };
        let cut = [
            even,
            even.wrapping_sub(1),
            even + 1,
            even.wrapping_sub(2),
            even + 2,
        ]
        .into_iter()
        .find(|&c| fits(c) && words.get(c - 1).is_some_and(|w| may_end_on(w)))
        .unwrap_or(even);
        cuts.push(cut);
        start = cut;
    }
    let mut out = Vec::new();
    let mut from = 0;
    for cut in cuts.into_iter().chain([words.len()]) {
        out.push(words.get(from..cut).unwrap_or(&[]).join(" "));
        from = cut;
    }
    out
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
    fn a_beat_does_not_end_on_a_word_that_opens_a_phrase() {
        let beats = split_beats(
            "ribuan warga Bekasi berangkat ke Jakarta sebelum matahari terbit",
            6,
        );
        assert_eq!(
            beats,
            [
                "ribuan warga Bekasi berangkat",
                "ke Jakarta sebelum matahari terbit"
            ]
        );
        let beats = split_beats(
            "Perjalanan yang di peta terlihat dekat di jam sibuk bisa memakan waktu",
            6,
        );
        assert!(
            beats
                .iter()
                .all(|b| !b.ends_with(" di") && !b.ends_with(" bisa") && !b.ends_with(" yang")),
            "{beats:?}"
        );
        assert_eq!(
            beats.join(" "),
            "Perjalanan yang di peta terlihat dekat di jam sibuk bisa memakan waktu"
        );
    }

    #[test]
    fn long_runs_are_cut_evenly_not_one_long_and_one_stub() {
        assert_eq!(split_beats("a b c d e f g", 6), ["a b c d", "e f g"]);
    }
    #[test]
    fn the_real_film_has_no_beat_ending_on_an_opener() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../helpers/film/specs/mrt_jakarta.json"
        );
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        let spec: serde_json::Value = serde_json::from_str(&text).unwrap();
        let mut bad = Vec::new();
        for shot in spec["shots"].as_array().unwrap() {
            let beats = split_beats(shot["narration"].as_str().unwrap_or(""), MAX_WORDS);
            let last = beats.len().saturating_sub(1);
            for (i, b) in beats.iter().enumerate() {
                let end = b.split(' ').next_back().unwrap_or("");
                if i < last && !may_end_on(end) {
                    bad.push(b.clone());
                }
            }
        }
        assert!(bad.is_empty(), "{bad:?}");
    }
}

//! What is posted, and when. No I/O: the clock is passed in.

use serde::{Deserialize, Serialize};

/// Seconds before its time that a post is sent, so YouTube can publish it on the minute.
pub const LEAD: u64 = 3600;
/// Attempts before a post is given up on.
pub const TRIES: u32 = 3;
/// Longest title YouTube accepts.
pub const TITLE: usize = 100;
/// Longest description, in characters (the limit is 5000 bytes).
pub const DESCRIPTION: usize = 1500;
/// Longest total of all tags, in characters.
pub const TAGS: usize = 400;

/// Where a post stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Waiting for its time.
    Waiting,
    /// Being sent now.
    Sending,
    /// On YouTube.
    Done,
    /// Given up on; see the error.
    Failed,
}

/// One film to put on YouTube.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Post {
    /// Its number.
    pub id: u32,
    /// The series it belongs to, if any.
    #[serde(default)]
    pub series: Option<u32>,
    /// Its place in the series, from 1.
    #[serde(default)]
    pub part: u32,
    /// The film, relative to the data folder.
    pub film: String,
    /// The title.
    pub title: String,
    /// The description.
    #[serde(default)]
    pub description: String,
    /// The tags.
    #[serde(default)]
    pub tags: Vec<String>,
    /// When it becomes public, in seconds since 1970.
    pub at: u64,
    /// Whether a person has said it may go out. What an agent made waits for this.
    #[serde(default = "yes")]
    pub approved: bool,
    /// Where it stands.
    pub state: State,
    /// Not tried before this time (backoff after a failure).
    #[serde(default)]
    pub not_before: u64,
    /// Attempts so far.
    #[serde(default)]
    pub tries: u32,
    /// The video's id on YouTube once it is there.
    #[serde(default)]
    pub video: Option<String>,
    /// Why the last attempt failed.
    #[serde(default)]
    pub error: Option<String>,
}

/// The default of [`Post::approved`].
///
/// # Complexity
/// O(1).
fn yes() -> bool {
    true
}

/// Why a post cannot be accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused(pub String);

/// Checks the words of a post against what YouTube accepts.
///
/// # Complexity
/// O(c) in the characters of the title, description and tags.
pub fn check(post: &Post) -> Result<(), Refused> {
    let title = post.title.trim();
    if title.is_empty() {
        return Err(Refused("the title is empty".into()));
    }
    if title.chars().count() > TITLE {
        return Err(Refused(format!("the title is over {TITLE} characters")));
    }
    let bad = |text: &str| text.contains('<') || text.contains('>');
    if bad(title) || bad(&post.description) || post.tags.iter().any(|t| bad(t)) {
        return Err(Refused("< and > are not allowed in the words".into()));
    }
    if post.description.chars().count() > DESCRIPTION {
        return Err(Refused(format!(
            "the description is over {DESCRIPTION} characters"
        )));
    }
    let tags: usize = post.tags.iter().map(|t| t.chars().count() + 1).sum();
    if tags > TAGS {
        return Err(Refused(format!("the tags are over {TAGS} characters")));
    }
    if post.film.is_empty() || post.film.contains("..") || post.film.starts_with('/') {
        return Err(Refused("the film must be inside the data folder".into()));
    }
    Ok(())
}

/// The description with `#Shorts` in it, which is how YouTube is told it is a Short.
///
/// # Complexity
/// O(d) in the description.
pub fn described(description: &str) -> String {
    let text = description.trim();
    if text.to_lowercase().contains("#shorts") {
        text.to_owned()
    } else if text.is_empty() {
        "#Shorts".to_owned()
    } else {
        format!("{text}\n\n#Shorts")
    }
}

/// The times of `count` posts, `every` seconds apart from `first`.
///
/// # Complexity
/// O(n) for n posts. Stops early rather than overflow.
pub fn slots(first: u64, every: u64, count: u32) -> Vec<u64> {
    (0..u64::from(count))
        .map_while(|n| every.checked_mul(n).and_then(|d| first.checked_add(d)))
        .collect()
}

/// The post to send now: the earliest waiting one whose time is within [`LEAD`].
///
/// # Complexity
/// O(n) for n posts.
pub fn due(posts: &[Post], now: u64) -> Option<u32> {
    posts
        .iter()
        .filter(|p| p.state == State::Waiting && p.approved)
        .filter(|p| p.not_before <= now && p.at.saturating_sub(LEAD) <= now)
        .min_by_key(|p| (p.at, p.id))
        .map(|p| p.id)
}

/// How a sent video should show up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Visibility {
    /// Public as soon as it is processed.
    Now,
    /// Private, then public at this moment (RFC 3339, UTC).
    At(String),
}

/// Public at once if its time has come, otherwise scheduled.
///
/// # Complexity
/// O(1).
pub fn visibility(at: u64, now: u64) -> Visibility {
    if at <= now + 60 {
        Visibility::Now
    } else {
        Visibility::At(rfc3339(at))
    }
}

/// `seconds` since 1970 as `YYYY-MM-DDTHH:MM:SSZ`.
///
/// # Complexity
/// O(1).
pub fn rfc3339(seconds: u64) -> String {
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let rest = seconds % 86_400;
    // Days to a calendar date (Howard Hinnant's civil-from-days).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// The post after one attempt: done, back to waiting after a pause, or given up.
///
/// # Complexity
/// O(1).
pub fn settled(mut post: Post, outcome: Result<String, String>, now: u64) -> Post {
    match outcome {
        Ok(video) => {
            post.state = State::Done;
            post.video = Some(video);
            post.error = None;
        }
        Err(why) => {
            post.tries += 1;
            post.error = Some(why);
            if post.tries >= TRIES {
                post.state = State::Failed;
            } else {
                post.state = State::Waiting;
                // 5 minutes, then 20: a bad connection often mends itself.
                post.not_before = now + 300 * 4u64.pow(post.tries - 1);
            }
        }
    }
    post
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post(id: u32, at: u64) -> Post {
        Post {
            id,
            series: None,
            part: 0,
            film: "explainers/1/film.mp4".into(),
            title: "A title".into(),
            description: String::new(),
            tags: vec![],
            at,
            approved: true,
            state: State::Waiting,
            not_before: 0,
            tries: 0,
            video: None,
            error: None,
        }
    }

    #[test]
    fn dates_are_written_the_way_youtube_reads_them() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339(1_767_225_600), "2026-01-01T00:00:00Z");
        assert_eq!(rfc3339(1_798_761_599), "2026-12-31T23:59:59Z");
    }

    #[test]
    fn the_earliest_post_inside_its_lead_goes_first() {
        let posts = vec![post(1, 10_000), post(2, 5_000), post(3, 1_000_000)];
        assert_eq!(due(&posts, 5_000), Some(2));
        assert_eq!(due(&posts, 4_000), Some(2), "one lead early");
        assert_eq!(due(&posts, 1_399), None, "nothing is within its lead yet");
        assert_eq!(due(&posts, 1_000_000), Some(2), "late ones go in order");
    }

    #[test]
    fn what_nobody_approved_is_never_due() {
        let mut waiting = post(1, 0);
        waiting.approved = false;
        assert_eq!(due(&[waiting.clone()], 100), None);
        waiting.approved = true;
        assert_eq!(due(&[waiting], 100), Some(1));
    }

    #[test]
    fn a_paused_or_finished_post_is_not_due() {
        let mut paused = post(1, 0);
        paused.not_before = 500;
        let mut done = post(2, 0);
        done.state = State::Done;
        assert_eq!(due(&[paused, done], 100), None);
    }

    #[test]
    fn a_future_post_is_scheduled_and_a_late_one_is_public() {
        assert_eq!(visibility(100, 100), Visibility::Now);
        assert_eq!(visibility(130, 100), Visibility::Now);
        assert_eq!(
            visibility(86_400, 0),
            Visibility::At("1970-01-02T00:00:00Z".into())
        );
    }

    #[test]
    fn slots_are_even_and_never_overflow() {
        assert_eq!(slots(100, 50, 3), vec![100, 150, 200]);
        assert!(slots(100, 50, 0).is_empty());
        assert_eq!(slots(u64::MAX - 1, 5, 3), vec![u64::MAX - 1]);
    }

    #[test]
    fn failures_back_off_then_give_up() {
        let first = settled(post(1, 0), Err("net".into()), 1000);
        assert_eq!(
            (first.state, first.not_before, first.tries),
            (State::Waiting, 1300, 1)
        );
        let second = settled(first, Err("net".into()), 2000);
        assert_eq!(second.not_before, 3200);
        let third = settled(second, Err("net".into()), 4000);
        assert_eq!(third.state, State::Failed);
        assert_eq!(third.error.as_deref(), Some("net"));
        let done = settled(post(2, 0), Ok("abc".into()), 0);
        assert_eq!(
            (done.state, done.video.as_deref()),
            (State::Done, Some("abc"))
        );
    }

    #[test]
    fn the_words_are_checked_against_what_youtube_takes() {
        assert!(check(&post(1, 0)).is_ok());
        let mut p = post(1, 0);
        p.title = "x".repeat(101);
        assert!(check(&p).is_err());
        p.title = "a <b>".into();
        assert!(check(&p).is_err());
        p.title = " ".into();
        assert!(check(&p).is_err());
        let mut p = post(1, 0);
        p.film = "../secret.mp4".into();
        assert!(check(&p).is_err());
        p.film = "/etc/passwd".into();
        assert!(check(&p).is_err());
        let mut p = post(1, 0);
        p.tags = vec!["t".repeat(399), "u".into()];
        assert!(check(&p).is_err());
    }

    #[test]
    fn shorts_is_added_once() {
        assert_eq!(described(""), "#Shorts");
        assert_eq!(described("About ore"), "About ore\n\n#Shorts");
        assert_eq!(described("Ore #shorts"), "Ore #shorts");
    }
}

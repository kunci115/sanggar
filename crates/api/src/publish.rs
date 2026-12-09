//! Routes of the YouTube connector: sign-in, posts, scheduled series and references.

use sanggar_app::ads::Error;
use sanggar_app::publisher::{self, NewPost, Overview};
use sanggar_app::studio::Studio;
use sanggar_publish::oauth::Client;
use sanggar_publish::research;
use sanggar_publish::series::{Part, Series, recap_of};
use serde_json::{Value, json};

use crate::ads::{progress, told};
use crate::routes::{Outgoing, parameter, refusal, reply};

/// Answers a request under `/api/publish`.
///
/// # Complexity
/// O(n) for n posts; writing a part is dominated by the model.
pub fn route(studio: &Studio, method: &str, rest: &[&str], query: &str, body: &[u8]) -> Outgoing {
    let outcome = match (method, rest) {
        ("GET", []) => Ok(overview(studio)),
        ("PUT", ["client"]) => client(studio, body),
        ("POST", ["connect"]) => connect(studio),
        ("DELETE", ["connect"]) => studio
            .publisher()
            .account()
            .sign_out()
            .map(|()| overview(studio))
            .map_err(mapped),
        ("GET", ["research"]) => look_up(query),
        ("POST", ["posts"]) => add_post(studio, body),
        ("DELETE", ["posts", id]) => with_id(id, |id| studio.publisher().remove_post(id), studio),
        ("POST", ["posts", id, "approve"]) => {
            with_id(id, |id| studio.publisher().approve(id), studio)
        }
        ("POST", ["posts", id, "retry"]) => {
            with_id(id, |id| studio.publisher().retry_post(id), studio)
        }
        ("POST", ["series"]) => add_series(studio, body),
        ("DELETE", ["series", id]) => {
            with_id(id, |id| studio.publisher().remove_series(id), studio)
        }
        ("POST", ["series", id, "write"]) => match id.parse() {
            Ok(id) => write(studio, id, body),
            Err(_) => Err(Error::Missing),
        },
        ("POST", ["series", id, "make"]) => match id.parse() {
            Ok(id) => make(studio, id, body),
            Err(_) => Err(Error::Missing),
        },
        ("POST", ["series", id, "attach"]) => match id.parse() {
            Ok(id) => attach(studio, id, body),
            Err(_) => Err(Error::Missing),
        },
        _ => return refusal(404, "no such route"),
    };
    outcome.unwrap_or_else(|error| told(error, "the agent is busy with another job"))
}

/// A publisher error as the error the routes answer with.
///
/// # Complexity
/// O(1).
fn mapped(error: publisher::Error) -> Error {
    match error {
        publisher::Error::Missing => Error::Missing,
        publisher::Error::Invalid(why) => Error::Invalid(why),
        publisher::Error::Storage(why) => Error::Storage(why),
    }
}

/// Runs `act` on a number from the address, then shows everything.
///
/// # Complexity
/// O(n) for n posts.
fn with_id(
    id: &str,
    act: impl FnOnce(u32) -> Result<(), publisher::Error>,
    studio: &Studio,
) -> Result<Outgoing, Error> {
    let id: u32 = id.parse().map_err(|_| Error::Missing)?;
    act(id).map_err(mapped)?;
    Ok(overview(studio))
}

/// Everything the page needs to draw the publishing screen. Secrets are never included.
///
/// # Complexity
/// O(n) for n posts.
fn overview(studio: &Studio) -> Outgoing {
    let Overview {
        client,
        connected,
        problem,
        posts,
        series,
    } = studio.publisher().overview();
    // How the film of each part stands, by explainer number.
    let making: serde_json::Map<String, Value> = series
        .iter()
        .flat_map(|s| s.parts.iter().filter_map(|p| p.explainer))
        .map(|e| (e.to_string(), progress(studio.explainers().rendering(e))))
        .collect();
    reply(
        200,
        &json!({
            "client": client,
            "connected": connected,
            "problem": problem,
            "posts": posts,
            "series": series,
            "making": making,
            "now": publisher::now(),
        }),
    )
}

/// Takes the Google OAuth client.
///
/// # Complexity
/// O(1).
fn client(studio: &Studio, body: &[u8]) -> Result<Outgoing, Error> {
    let asked: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    // The file Google offers to download wraps the client in "installed" (or "web").
    if asked.get("web").is_some() {
        return Err(Error::Invalid(
            "that is a Web client: create one of type Desktop app instead".to_owned(),
        ));
    }
    let inner = asked.get("installed").unwrap_or(&asked);
    let text = |name: &str| {
        inner
            .get(name)
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned()
    };
    let new = Client {
        client_id: text("client_id"),
        client_secret: text("client_secret"),
    };
    studio
        .publisher()
        .account()
        .set_client(new)
        .map_err(mapped)?;
    Ok(overview(studio))
}

/// Starts the sign-in; the address to open in the browser.
///
/// # Complexity
/// O(1).
fn connect(studio: &Studio) -> Result<Outgoing, Error> {
    let url = studio.publisher().account().begin().map_err(mapped)?;
    Ok(reply(200, &json!({ "url": url })))
}

/// Looks a topic up on Wikipedia.
///
/// # Complexity
/// O(q + a): one request.
fn look_up(query: &str) -> Result<Outgoing, Error> {
    let words = parameter(query, "q").map(sanggar_publish::oauth::decode);
    let lang = parameter(query, "lang").unwrap_or("en");
    let found = research::search(words.as_deref().unwrap_or(""), lang).map_err(Error::Invalid)?;
    Ok(reply(200, &json!({ "references": found })))
}

/// A new post.
///
/// # Complexity
/// O(n) for n posts.
fn add_post(studio: &Studio, body: &[u8]) -> Result<Outgoing, Error> {
    let new: NewPost =
        serde_json::from_slice(body).map_err(|e| Error::Invalid(format!("not a post: {e}")))?;
    studio.publisher().add_post(new).map_err(mapped)?;
    Ok(overview(studio))
}

/// A new series from its title, premise and the titles of its parts.
///
/// # Complexity
/// O(p) for p parts.
fn add_series(studio: &Studio, body: &[u8]) -> Result<Outgoing, Error> {
    let asked: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let text = |name: &str| {
        asked
            .get(name)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let parts: Vec<Part> = asked
        .get("parts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|title| Part {
            title: title.to_owned(),
            recap: String::new(),
            post: None,
            explainer: None,
        })
        .collect();
    let hours = asked
        .get("every_hours")
        .and_then(Value::as_u64)
        .unwrap_or(24);
    let new = Series {
        id: 0,
        title: text("title"),
        premise: text("premise"),
        parts,
        every: hours.saturating_mul(3600),
        first: asked.get("first").and_then(Value::as_u64).unwrap_or(0),
    };
    studio.publisher().add_series(new).map_err(mapped)?;
    Ok(overview(studio))
}

/// Has the agent draft one part, continuing the ones before it. With `research`, Wikipedia is
/// asked first and its text goes along with the brief.
///
/// # Complexity
/// O(c) in the sizes involved; the model dominates.
fn write(studio: &Studio, id: u32, body: &[u8]) -> Result<Outgoing, Error> {
    let asked: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let part = asked
        .get("part")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| Error::Invalid("`part` must be a number".to_owned()))?;
    let searched = asked
        .get("research")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let lang = asked.get("lang").and_then(Value::as_str).unwrap_or("en");
    let references = if searched.is_empty() {
        Vec::new()
    } else {
        research::search(searched, lang).map_err(Error::Invalid)?
    };
    let brief = studio
        .publisher()
        .brief(id, part, &research::facts(&references))
        .map_err(mapped)?;
    let draft = studio.explainers().continue_story(&brief)?;
    Ok(reply(
        200,
        &json!({ "draft": draft, "references": references, "brief": brief }),
    ))
}

/// Ties a finished explainer film to a part and schedules it.
///
/// # Complexity
/// O(n + p) for n posts and p parts.
fn attach(studio: &Studio, id: u32, body: &[u8]) -> Result<Outgoing, Error> {
    let asked: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let part = asked
        .get("part")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| Error::Invalid("`part` must be a number".to_owned()))?;
    let explainer = asked
        .get("explainer")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| Error::Invalid("`explainer` must be a number".to_owned()))?;
    let made = studio.explainers();
    if made.video(explainer).is_none() {
        return Err(Error::Invalid("that explainer has no film yet".to_owned()));
    }
    let recap = recap_of(&made.get(explainer)?.lines);
    studio
        .publisher()
        .attach(
            id,
            part,
            &format!("explainers/{explainer}/film.mp4"),
            &recap,
            Some(explainer),
            true,
        )
        .map_err(mapped)?;
    Ok(overview(studio))
}

/// Has the agent write part `part` and keeps the script in a new explainer, not yet drawn. The
/// person reads and changes it in the editor and presses the button there; the film is then
/// scheduled by the publisher and waits for approval.
///
/// # Complexity
/// O(c) in the sizes involved; the model and the film dominate.
fn make(studio: &Studio, id: u32, body: &[u8]) -> Result<Outgoing, Error> {
    let asked: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let part = asked
        .get("part")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| Error::Invalid("`part` must be a number".to_owned()))?;
    let written = write_part(studio, id, part, &asked)?;
    let wanted = written.wanted.clone();
    let explainers = studio.explainers();
    let name = studio
        .publisher()
        .overview()
        .series
        .iter()
        .find(|s| s.id == id)
        .map_or_else(String::new, |s| format!("{} · part {}", s.title, part + 1));
    let made = explainers.create(&name.chars().take(100).collect::<String>())?;
    let mut one = explainers.get(made)?;
    one.template = "stage".to_owned();
    one.labels = written.lines.iter().map(|_| "compose".to_owned()).collect();
    one.lines = written.lines;
    one.signs = written.signs;
    one.shots = written.shots;
    one.recipes = written.recipes;
    one.voice = true;
    one.music = true;
    one.language = "other".to_owned();
    explainers.save(made, &one)?;
    studio.publisher().making(id, part, made).map_err(mapped)?;
    // The film is not drawn yet: the script is read and changed first, in the editor.
    Ok(reply(
        200,
        &json!({ "explainer": made, "wanted": wanted, "now": publisher::now() }),
    ))
}

/// The agent's draft of one part, with references first if they were asked for.
///
/// # Complexity
/// O(c) in the sizes involved; the model dominates.
fn write_part(
    studio: &Studio,
    id: u32,
    part: usize,
    asked: &Value,
) -> Result<sanggar_app::director::Draft, Error> {
    let searched = asked
        .get("research")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let lang = asked.get("lang").and_then(Value::as_str).unwrap_or("en");
    let references = if searched.is_empty() {
        Vec::new()
    } else {
        research::search(searched, lang).map_err(Error::Invalid)?
    };
    let brief = studio
        .publisher()
        .brief(id, part, &research::facts(&references))
        .map_err(mapped)?;
    studio.explainers().continue_story(&brief)
}

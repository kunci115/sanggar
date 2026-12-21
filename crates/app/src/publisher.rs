//! The queue of films going to YouTube, the sign-in, and the thread that sends them on time.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use sanggar_publish::oauth::{self, Client, Token};
use sanggar_publish::plan::{self, Post, State};
use sanggar_publish::series::{self, Series};
use sanggar_publish::youtube::{Meta, Youtube};
use serde::{Deserialize, Serialize};

/// How often the thread looks for a post that is due.
const EVERY: Duration = Duration::from_secs(30);
/// How long a sign-in waits for the browser to come back.
const PATIENCE: Duration = Duration::from_secs(300);

/// Why something was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// There is no such post or series.
    Missing,
    /// The words or the choice are not acceptable.
    Invalid(String),
    /// The files could not be kept or read.
    Storage(String),
}

/// Sends a film somewhere. The real one is YouTube; tests use another.
pub trait Sender: Send + Sync {
    /// Whether it is signed in.
    ///
    /// # Complexity
    /// O(1).
    fn connected(&self) -> bool;
    /// Sends `film`; the video's id.
    ///
    /// # Complexity
    /// O(s) in the size of the file.
    fn send(&self, film: &Path, meta: &Meta, now: u64) -> Result<String, String>;
}

/// What is kept about the Google account: the client the person made and the tokens.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    client: Option<Client>,
    #[serde(default)]
    token: Option<Token>,
}

/// The sign-in to YouTube, kept in one private file.
pub struct Account {
    file: PathBuf,
    youtube: Youtube,
    saved: Mutex<Saved>,
    /// What went wrong with the last sign-in, for the page.
    problem: Mutex<Option<String>>,
}

impl Account {
    /// The account kept in `file`; empty when there is none yet.
    ///
    /// # Complexity
    /// O(1).
    pub fn open(file: &Path, youtube: Youtube) -> Self {
        let saved = std::fs::read(file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            file: file.to_path_buf(),
            youtube,
            saved: Mutex::new(saved),
            problem: Mutex::new(None),
        }
    }

    /// Writes the file so that only this user can read it.
    ///
    /// # Complexity
    /// O(1).
    fn keep(&self, saved: &Saved) -> Result<(), Error> {
        use std::os::unix::fs::OpenOptionsExt;
        let bytes = serde_json::to_vec_pretty(saved).map_err(|e| Error::Storage(e.to_string()))?;
        let partial = self.file.with_extension("part");
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&partial)
            .map_err(storage)?;
        file.write_all(&bytes).map_err(storage)?;
        file.sync_all().map_err(storage)?;
        std::fs::rename(&partial, &self.file).map_err(storage)
    }

    /// Takes the OAuth client the person made in Google Cloud.
    ///
    /// # Complexity
    /// O(1).
    pub fn set_client(&self, client: Client) -> Result<(), Error> {
        if client.client_id.trim().is_empty() || client.client_id.len() > 300 {
            return Err(Error::Invalid("the client id is empty or too long".into()));
        }
        if client.client_secret.len() > 300 {
            return Err(Error::Invalid("the client secret is too long".into()));
        }
        let mut saved = lock(&self.saved);
        // A different client cannot use the old sign-in.
        if saved.client.as_ref() != Some(&client) {
            saved.token = None;
        }
        saved.client = Some(client);
        self.keep(&saved)
    }

    /// Whether a client was given.
    ///
    /// # Complexity
    /// O(1).
    pub fn has_client(&self) -> bool {
        lock(&self.saved).client.is_some()
    }

    /// What went wrong the last time, if anything.
    ///
    /// # Complexity
    /// O(1).
    pub fn problem(&self) -> Option<String> {
        lock(&self.problem).clone()
    }

    /// Forgets the sign-in but keeps the client.
    ///
    /// # Complexity
    /// O(1).
    pub fn sign_out(&self) -> Result<(), Error> {
        let mut saved = lock(&self.saved);
        saved.token = None;
        self.keep(&saved)
    }

    /// Starts a sign-in: listens on a free loopback port for the browser's return and gives the
    /// address to open. The rest happens on its own thread.
    ///
    /// # Complexity
    /// O(1) here; the thread waits at most [`PATIENCE`].
    pub fn begin(self: &Arc<Self>) -> Result<String, Error> {
        let client = lock(&self.saved)
            .client
            .clone()
            .ok_or_else(|| Error::Invalid("give the client id first".into()))?;
        let listener = TcpListener::bind("127.0.0.1:0").map_err(storage)?;
        listener.set_nonblocking(true).map_err(storage)?;
        let port = listener.local_addr().map_err(storage)?.port();
        let redirect = format!("http://127.0.0.1:{port}");
        let random = random()?;
        let verifier = oauth::verifier(&take32(&random));
        let state = oauth::verifier(&take32(random.get(32..).unwrap_or(&[])));
        let url = oauth::auth_url(&client, &redirect, &oauth::challenge(&verifier), &state);
        *lock(&self.problem) = None;
        let account = Arc::clone(self);
        std::thread::Builder::new()
            .name("sanggar-sign-in".to_owned())
            .spawn(move || {
                let outcome = account.finish(&listener, &client, &verifier, &state, &redirect);
                *lock(&account.problem) = outcome.err();
            })
            .map_err(storage)?;
        Ok(url)
    }

    /// Waits for the browser, trades the code for tokens and keeps them.
    ///
    /// # Complexity
    /// O(1); waits at most [`PATIENCE`].
    fn finish(
        &self,
        listener: &TcpListener,
        client: &Client,
        verifier: &str,
        state: &str,
        redirect: &str,
    ) -> Result<(), String> {
        let until = Instant::now() + PATIENCE;
        loop {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let line = first_line(&mut stream);
                    // Anything else knocking on the port (a favicon, a scanner) is ignored.
                    if !line.contains("code=") && !line.contains("error=") {
                        let _ = reply(&mut stream, "Waiting for the sign-in.");
                        continue;
                    }
                    let code = oauth::code_in(&line, state);
                    let _ = reply(
                        &mut stream,
                        if code.is_ok() {
                            "Signed in. You can close this tab and go back to Sanggar."
                        } else {
                            "The sign-in did not work. Go back to Sanggar."
                        },
                    );
                    let token = self
                        .youtube
                        .sign_in(client, &code?, verifier, redirect, now())?;
                    let mut saved = lock(&self.saved);
                    saved.token = Some(token);
                    return self.keep(&saved).map_err(|e| format!("{e:?}"));
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() > until {
                        return Err("the sign-in was not finished in 5 minutes".into());
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => return Err(e.to_string()),
            }
        }
    }
}

impl Sender for Account {
    /// # Complexity
    /// O(1).
    fn connected(&self) -> bool {
        lock(&self.saved).token.is_some()
    }

    /// # Complexity
    /// O(s) in the size of the file.
    fn send(&self, film: &Path, meta: &Meta, now: u64) -> Result<String, String> {
        let (client, token) = {
            let saved = lock(&self.saved);
            (saved.client.clone(), saved.token.clone())
        };
        let (Some(client), Some(token)) = (client, token) else {
            return Err("not signed in to YouTube".into());
        };
        let fresh = self.youtube.fresh(&client, &token, now)?;
        if fresh != token {
            let mut saved = lock(&self.saved);
            saved.token = Some(fresh.clone());
            self.keep(&saved).map_err(|e| format!("{e:?}"))?;
        }
        self.youtube.upload(&fresh.access, film, meta)
    }
}

/// Everything about posting, kept in one file.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Book {
    #[serde(default)]
    posts: Vec<Post>,
    #[serde(default)]
    series: Vec<Series>,
}

/// What the page shows.
#[derive(Debug, Clone)]
pub struct Overview {
    /// Whether a Google client was given.
    pub client: bool,
    /// Whether the sign-in is done.
    pub connected: bool,
    /// What went wrong with the last sign-in.
    pub problem: Option<String>,
    /// Every post.
    pub posts: Vec<Post>,
    /// Every series.
    pub series: Vec<Series>,
}

/// The words of a new post.
#[derive(Debug, Clone, Deserialize)]
pub struct NewPost {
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
}

/// The queue of posts.
pub struct Publisher {
    home: PathBuf,
    file: PathBuf,
    book: Mutex<Book>,
    account: Arc<Account>,
    sender: Arc<dyn Sender>,
    /// Held while one post is being sent, so two never go at once.
    sending: Mutex<()>,
}

impl Publisher {
    /// The publisher for the data folder `home`, sending through `sender`.
    ///
    /// # Complexity
    /// O(n) for n posts kept.
    pub fn open(home: &Path, account: Arc<Account>, sender: Arc<dyn Sender>) -> Self {
        let dir = home.join("publish");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("book.json");
        let mut book: Book = std::fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        // Closed in the middle of sending: it never finished, so it is tried again.
        for post in &mut book.posts {
            if post.state == State::Sending {
                post.state = State::Waiting;
            }
        }
        Self {
            home: home.to_path_buf(),
            file,
            book: Mutex::new(book),
            account,
            sender,
            sending: Mutex::new(()),
        }
    }

    /// The sign-in, for the page to drive.
    ///
    /// # Complexity
    /// O(1).
    pub fn account(&self) -> &Arc<Account> {
        &self.account
    }

    /// Keeps the book.
    ///
    /// # Complexity
    /// O(n) for n posts.
    fn keep(&self, book: &Book) -> Result<(), Error> {
        let bytes = serde_json::to_vec_pretty(book).map_err(|e| Error::Storage(e.to_string()))?;
        sanggar_media::file::write_atomically(&self.file, &bytes).map_err(storage)
    }

    /// Everything, for the page.
    ///
    /// # Complexity
    /// O(n) for n posts.
    pub fn overview(&self) -> Overview {
        let book = lock(&self.book).clone();
        Overview {
            client: self.account.has_client(),
            connected: self.sender.connected(),
            problem: self.account.problem(),
            posts: book.posts,
            series: book.series,
        }
    }

    /// The film's real path, if it is a file inside the data folder.
    ///
    /// # Complexity
    /// O(p) in the length of the path.
    fn film_path(&self, relative: &str) -> Result<PathBuf, Error> {
        let path = self.home.join(relative);
        let inside = path
            .canonicalize()
            .ok()
            .zip(self.home.canonicalize().ok())
            .filter(|(path, home)| path.starts_with(home) && path.is_file());
        inside
            .map(|(path, _)| path)
            .ok_or_else(|| Error::Invalid("that film does not exist yet".into()))
    }

    /// Adds a post; its number.
    ///
    /// # Complexity
    /// O(n) for n posts.
    pub fn add_post(&self, new: NewPost) -> Result<u32, Error> {
        self.film_path(&new.film)?;
        let mut book = lock(&self.book);
        let id = book.posts.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        let post = Post {
            id,
            series: None,
            part: 0,
            film: new.film,
            title: new.title.trim().to_owned(),
            description: new.description,
            tags: new.tags,
            at: new.at,
            approved: true,
            state: State::Waiting,
            not_before: 0,
            tries: 0,
            video: None,
            error: None,
        };
        plan::check(&post).map_err(|e| Error::Invalid(e.0))?;
        book.posts.push(post);
        self.keep(&book)?;
        Ok(id)
    }

    /// Takes a post off the list. One that is being sent cannot be taken.
    ///
    /// # Complexity
    /// O(n) for n posts.
    pub fn remove_post(&self, id: u32) -> Result<(), Error> {
        let mut book = lock(&self.book);
        let at = book
            .posts
            .iter()
            .position(|p| p.id == id)
            .ok_or(Error::Missing)?;
        if book
            .posts
            .get(at)
            .is_some_and(|p| p.state == State::Sending)
        {
            return Err(Error::Invalid("it is being sent now".into()));
        }
        book.posts.remove(at);
        for series in &mut book.series {
            for part in &mut series.parts {
                if part.post == Some(id) {
                    part.post = None;
                }
            }
        }
        self.keep(&book)
    }

    /// Puts a failed post back in line.
    ///
    /// # Complexity
    /// O(n) for n posts.
    pub fn retry_post(&self, id: u32) -> Result<(), Error> {
        let mut book = lock(&self.book);
        let post = book
            .posts
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or(Error::Missing)?;
        if post.state != State::Failed {
            return Err(Error::Invalid("only a failed post can be retried".into()));
        }
        post.state = State::Waiting;
        post.tries = 0;
        post.not_before = 0;
        post.error = None;
        self.keep(&book)
    }

    /// Adds a series; its number.
    ///
    /// # Complexity
    /// O(p) for p parts.
    pub fn add_series(&self, mut new: Series) -> Result<u32, Error> {
        series::check(&new).map_err(|e| Error::Invalid(e.0))?;
        let mut book = lock(&self.book);
        new.id = book.series.iter().map(|s| s.id).max().unwrap_or(0) + 1;
        for part in &mut new.parts {
            part.post = None;
        }
        let id = new.id;
        book.series.push(new);
        self.keep(&book)?;
        Ok(id)
    }

    /// Removes a series; its waiting posts go with it, sent ones stay.
    ///
    /// # Complexity
    /// O(n + p) for n posts and p parts.
    pub fn remove_series(&self, id: u32) -> Result<(), Error> {
        let mut book = lock(&self.book);
        let at = book
            .series
            .iter()
            .position(|s| s.id == id)
            .ok_or(Error::Missing)?;
        book.series.remove(at);
        book.posts
            .retain(|p| p.series != Some(id) || matches!(p.state, State::Done | State::Sending));
        self.keep(&book)
    }

    /// What to tell the agent to write part `index` of series `id`.
    ///
    /// # Complexity
    /// O(c) in the characters of the series.
    pub fn brief(&self, id: u32, index: usize, facts: &str) -> Result<String, Error> {
        let book = lock(&self.book);
        let one = book
            .series
            .iter()
            .find(|s| s.id == id)
            .ok_or(Error::Missing)?;
        if index >= one.parts.len() {
            return Err(Error::Missing);
        }
        Ok(series::brief(one, index, facts))
    }

    /// Ties a made film to part `index` of series `id` and schedules it where the part falls.
    /// Doing it again moves the same post.
    ///
    /// # Complexity
    /// O(n + p) for n posts and p parts.
    pub fn attach(
        &self,
        id: u32,
        index: usize,
        film: &str,
        recap: &str,
        explainer: Option<u32>,
        approved: bool,
    ) -> Result<u32, Error> {
        self.film_path(film)?;
        let mut book = lock(&self.book);
        let at = book
            .series
            .iter()
            .position(|s| s.id == id)
            .ok_or(Error::Missing)?;
        let one = book.series.get(at).ok_or(Error::Missing)?.clone();
        let part = one.parts.get(index).ok_or(Error::Missing)?;
        let when = plan::slots(
            one.first,
            one.every,
            u32::try_from(index + 1).unwrap_or(u32::MAX),
        )
        .get(index)
        .copied()
        .ok_or_else(|| Error::Invalid("the schedule runs past the end of time".into()))?;
        let title = format!("{} · {}/{}", part.title.trim(), index + 1, one.parts.len());
        let number = match part.post {
            Some(old)
                if book
                    .posts
                    .iter()
                    .any(|p| p.id == old && p.state != State::Done) =>
            {
                old
            }
            _ => book.posts.iter().map(|p| p.id).max().unwrap_or(0) + 1,
        };
        let post = Post {
            id: number,
            series: Some(id),
            part: u32::try_from(index + 1).unwrap_or(u32::MAX),
            film: film.to_owned(),
            title: title.chars().take(plan::TITLE).collect(),
            description: format!(
                "{}\n\nPart {} of {}.",
                one.title.trim(),
                index + 1,
                one.parts.len()
            ),
            tags: vec![],
            at: when,
            approved,
            state: State::Waiting,
            not_before: 0,
            tries: 0,
            video: None,
            error: None,
        };
        plan::check(&post).map_err(|e| Error::Invalid(e.0))?;
        match book.posts.iter_mut().find(|p| p.id == number) {
            Some(old) => *old = post,
            None => book.posts.push(post),
        }
        if let Some(part) = book.series.get_mut(at).and_then(|s| s.parts.get_mut(index)) {
            part.post = Some(number);
            part.explainer = explainer;
            if !recap.trim().is_empty() {
                part.recap = recap.trim().to_owned();
            }
        }
        self.keep(&book)?;
        Ok(number)
    }

    /// Says a post may go out.
    ///
    /// # Complexity
    /// O(n) for n posts.
    pub fn approve(&self, id: u32) -> Result<(), Error> {
        let mut book = lock(&self.book);
        let post = book
            .posts
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or(Error::Missing)?;
        post.approved = true;
        self.keep(&book)
    }

    /// Records which explainer is making part `index` of series `id`.
    ///
    /// # Complexity
    /// O(n) for n series.
    pub fn making(&self, id: u32, index: usize, explainer: u32) -> Result<(), Error> {
        let mut book = lock(&self.book);
        let part = book
            .series
            .iter_mut()
            .find(|s| s.id == id)
            .and_then(|s| s.parts.get_mut(index))
            .ok_or(Error::Missing)?;
        part.explainer = Some(explainer);
        let old = part.post.take();
        // The post of a film that is being replaced goes with it, unless it is already out.
        if let Some(old) = old {
            book.posts
                .retain(|p| p.id != old || matches!(p.state, State::Done | State::Sending));
        }
        self.keep(&book)
    }

    /// Schedules the parts whose film has been made since. Their posts wait for approval,
    /// because nobody has watched what the agent wrote.
    ///
    /// # Complexity
    /// O(p) for p parts, plus the files of those adopted.
    pub fn adopt(&self) {
        let ready: Vec<(u32, usize, u32)> = lock(&self.book)
            .series
            .iter()
            .flat_map(|s| {
                s.parts.iter().enumerate().filter_map(move |(at, part)| {
                    part.explainer
                        .filter(|_| part.post.is_none())
                        .map(|e| (s.id, at, e))
                })
            })
            .collect();
        for (series, index, explainer) in ready {
            let film = format!("explainers/{explainer}/film.mp4");
            if self.film_path(&film).is_err() {
                continue;
            }
            let recap = self.recap(explainer);
            let _ = self.attach(series, index, &film, &recap, Some(explainer), false);
        }
    }

    /// A short account of an explainer's lines, for the parts after it.
    ///
    /// # Complexity
    /// O(s) in the size of its file.
    fn recap(&self, explainer: u32) -> String {
        let path = self
            .home
            .join(format!("explainers/{explainer}/explainer.json"));
        let lines: Vec<String> = std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .and_then(|v| v.get("lines").cloned())
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        series::recap_of(&lines)
    }

    /// Sends the post that is due, if there is one. Whether one was handled.
    ///
    /// # Complexity
    /// O(n + s) for n posts and a file of s bytes.
    pub fn tick(&self, now: u64) -> bool {
        let _one = lock(&self.sending);
        self.adopt();
        if !self.sender.connected() {
            return false;
        }
        let (post, meta) = {
            let mut book = lock(&self.book);
            let Some(id) = plan::due(&book.posts, now) else {
                return false;
            };
            let Some(post) = book.posts.iter_mut().find(|p| p.id == id) else {
                return false;
            };
            post.state = State::Sending;
            let copy = post.clone();
            let _ = self.keep(&book);
            let meta = Meta {
                title: copy.title.clone(),
                description: copy.description.clone(),
                tags: copy.tags.clone(),
                visibility: plan::visibility(copy.at, now),
            };
            (copy, meta)
        };
        let outcome = self
            .film_path(&post.film)
            .map_err(|_| "the film is gone".to_owned())
            .and_then(|film| self.sender.send(&film, &meta, now));
        let settled = plan::settled(post, outcome, now);
        let mut book = lock(&self.book);
        if let Some(slot) = book.posts.iter_mut().find(|p| p.id == settled.id) {
            *slot = settled;
        }
        let _ = self.keep(&book);
        true
    }

    /// Starts the thread that sends posts on time. It stops by itself when the publisher goes.
    ///
    /// # Complexity
    /// O(1) here; each round is O(n) for n posts.
    pub fn run(this: &Arc<Self>) {
        let weak: Weak<Self> = Arc::downgrade(this);
        let _ = std::thread::Builder::new()
            .name("sanggar-publisher".to_owned())
            .spawn(move || {
                loop {
                    std::thread::sleep(EVERY);
                    let Some(publisher) = weak.upgrade() else {
                        return;
                    };
                    // One at a time, but catch up when several are late.
                    while publisher.tick(now()) {}
                }
            });
    }
}

/// Seconds since 1970.
///
/// # Complexity
/// O(1).
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// 64 random bytes from the system.
///
/// # Complexity
/// O(1).
fn random() -> Result<Vec<u8>, Error> {
    let mut bytes = vec![0u8; 64];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(storage)?;
    Ok(bytes)
}

/// The first 32 bytes of `bytes`, padded with zeros.
///
/// # Complexity
/// O(1).
fn take32(bytes: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    for (slot, byte) in out.iter_mut().zip(bytes) {
        *slot = *byte;
    }
    out
}

/// The first line of what a browser sent. A request may arrive in pieces, so this reads up to
/// the blank line that ends its head, not just once: the first piece alone can look like a
/// stray request, and hanging up with part of the head unread resets the connection under the
/// page that was just sent.
///
/// # Complexity
/// O(1): at most 4 KiB are read, in at most 5 seconds.
fn first_line(stream: &mut TcpStream) -> String {
    let _ = stream.set_nonblocking(false);
    let until = Instant::now() + Duration::from_secs(5);
    let mut buffer = [0u8; 4096];
    let mut have = 0;
    while let Some(room) = buffer.get_mut(have..).filter(|room| !room.is_empty()) {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() || stream.set_read_timeout(Some(left)).is_err() {
            break;
        }
        let read = stream.read(room).unwrap_or(0);
        if read == 0 {
            break;
        }
        // The end of the head may straddle two reads: look from three bytes before the new ones.
        let from = have.saturating_sub(3);
        have += read;
        if buffer
            .get(from..have)
            .is_some_and(|new| new.windows(4).any(|w| w == b"\r\n\r\n"))
        {
            break;
        }
    }
    let text = String::from_utf8_lossy(buffer.get(..have).unwrap_or(&[])).into_owned();
    text.lines().next().unwrap_or("").to_owned()
}

/// A small page for the browser that came back.
///
/// # Complexity
/// O(m) in the message.
fn reply(stream: &mut TcpStream, message: &str) -> std::io::Result<()> {
    let page = format!("<!doctype html><meta charset=utf-8><title>Sanggar</title><p>{message}</p>");
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
        page.len()
    )
}

/// An I/O failure as an [`Error`].
///
/// # Complexity
/// O(1).
fn storage(error: std::io::Error) -> Error {
    Error::Storage(error.to_string())
}

/// The data of a mutex even if a thread died holding it.
///
/// # Complexity
/// O(1).
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sanggar_publish::plan::Visibility;
    use sanggar_publish::series::Part;

    /// A sender that records what it was given.
    struct Fake {
        connected: bool,
        fail: Mutex<bool>,
        sent: Mutex<Vec<(String, Visibility)>>,
    }

    impl Sender for Fake {
        fn connected(&self) -> bool {
            self.connected
        }
        fn send(&self, _film: &Path, meta: &Meta, _now: u64) -> Result<String, String> {
            if *lock(&self.fail) {
                return Err("net".into());
            }
            lock(&self.sent).push((meta.title.clone(), meta.visibility.clone()));
            Ok(format!("vid-{}", lock(&self.sent).len()))
        }
    }

    fn setup(connected: bool) -> (tempdir::Dir, Publisher, Arc<Fake>) {
        let dir = tempdir::Dir::new();
        std::fs::create_dir_all(dir.path().join("explainers/1")).expect("dir");
        std::fs::write(dir.path().join("explainers/1/film.mp4"), b"film").expect("film");
        let fake = Arc::new(Fake {
            connected,
            fail: Mutex::new(false),
            sent: Mutex::new(Vec::new()),
        });
        let account = Arc::new(Account::open(
            &dir.path().join("publish-account.json"),
            Youtube::default(),
        ));
        let publisher = Publisher::open(dir.path(), account, fake.clone());
        (dir, publisher, fake)
    }

    mod tempdir {
        use std::path::{Path, PathBuf};
        pub struct Dir(PathBuf);
        impl Dir {
            pub fn new() -> Self {
                use std::sync::atomic::{AtomicU32, Ordering};
                static N: AtomicU32 = AtomicU32::new(0);
                let path = std::env::temp_dir().join(format!(
                    "sanggar-pub-{}-{}",
                    std::process::id(),
                    N.fetch_add(1, Ordering::Relaxed)
                ));
                std::fs::create_dir_all(&path).expect("temp dir");
                Self(path)
            }
            pub fn path(&self) -> &Path {
                &self.0
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    fn new_post(at: u64) -> NewPost {
        NewPost {
            film: "explainers/1/film.mp4".into(),
            title: "Gold".into(),
            description: String::new(),
            tags: vec![],
            at,
        }
    }

    #[test]
    fn a_film_outside_the_folder_or_missing_is_refused() {
        let (_dir, publisher, _) = setup(true);
        let mut bad = new_post(0);
        bad.film = "../etc/passwd".into();
        assert!(matches!(publisher.add_post(bad), Err(Error::Invalid(_))));
        let mut gone = new_post(0);
        gone.film = "explainers/9/film.mp4".into();
        assert!(matches!(publisher.add_post(gone), Err(Error::Invalid(_))));
        assert_eq!(publisher.add_post(new_post(0)), Ok(1));
    }

    #[test]
    fn a_post_waits_for_its_lead_then_goes_scheduled() {
        let (_dir, publisher, fake) = setup(true);
        assert!(publisher.add_post(new_post(100_000)).is_ok());
        assert!(!publisher.tick(1_000), "far too early");
        assert!(publisher.tick(100_000 - plan::LEAD));
        let sent = lock(&fake.sent).clone();
        assert_eq!(sent.len(), 1);
        assert!(matches!(sent.first(), Some((_, Visibility::At(_)))));
        let post = publisher.overview().posts.remove(0);
        assert_eq!(
            (post.state, post.video.as_deref()),
            (State::Done, Some("vid-1"))
        );
        assert!(!publisher.tick(200_000), "a sent post is not sent twice");
    }

    #[test]
    fn nothing_is_sent_when_not_signed_in() {
        let (_dir, publisher, fake) = setup(false);
        assert!(publisher.add_post(new_post(0)).is_ok());
        assert!(!publisher.tick(10));
        assert!(lock(&fake.sent).is_empty());
    }

    #[test]
    fn a_failure_waits_then_gives_up_and_can_be_retried() {
        let (_dir, publisher, fake) = setup(true);
        assert!(publisher.add_post(new_post(0)).is_ok());
        *lock(&fake.fail) = true;
        assert!(publisher.tick(10));
        assert!(!publisher.tick(11), "paused after a failure");
        assert!(publisher.tick(10 + 300));
        assert!(publisher.tick(10 + 300 + 1200));
        let post = publisher.overview().posts.remove(0);
        assert_eq!((post.state, post.tries), (State::Failed, 3));
        *lock(&fake.fail) = false;
        assert_eq!(publisher.retry_post(1), Ok(()));
        assert!(publisher.tick(99_999));
        assert_eq!(
            publisher.retry_post(1),
            Err(Error::Invalid("only a failed post can be retried".into()))
        );
    }

    #[test]
    fn a_post_that_was_sending_when_closed_is_tried_again() {
        let (dir, publisher, _) = setup(true);
        assert!(publisher.add_post(new_post(0)).is_ok());
        {
            let mut book = lock(&publisher.book);
            if let Some(post) = book.posts.first_mut() {
                post.state = State::Sending;
            }
            publisher.keep(&book).expect("keep");
        }
        let account = Arc::new(Account::open(
            &dir.path().join("a.json"),
            Youtube::default(),
        ));
        let again = Publisher::open(
            dir.path(),
            account,
            Arc::new(Fake {
                connected: true,
                fail: Mutex::new(false),
                sent: Mutex::new(vec![]),
            }),
        );
        assert_eq!(
            again.overview().posts.first().map(|p| p.state),
            Some(State::Waiting)
        );
    }

    fn story() -> Series {
        let part = |t: &str| Part {
            title: t.into(),
            recap: String::new(),
            post: None,
            explainer: None,
        };
        Series {
            id: 0,
            title: "The Pit".into(),
            premise: "A surveyor finds gold.".into(),
            parts: vec![part("One"), part("Two"), part("Three")],
            every: 86_400,
            first: 1_000_000,
        }
    }

    #[test]
    fn parts_fall_one_period_apart_and_carry_the_story_forward() {
        let (_dir, publisher, _) = setup(true);
        let id = publisher.add_series(story()).expect("series");
        let first = publisher
            .attach(id, 0, "explainers/1/film.mp4", "She drills.", Some(1), true)
            .expect("one");
        let third = publisher
            .attach(id, 2, "explainers/1/film.mp4", "", None, true)
            .expect("three");
        let overview = publisher.overview();
        let at = |n: u32| overview.posts.iter().find(|p| p.id == n).map(|p| p.at);
        assert_eq!(at(first), Some(1_000_000));
        assert_eq!(at(third), Some(1_000_000 + 2 * 86_400));
        let brief = publisher.brief(id, 1, "").expect("brief");
        assert!(brief.contains("She drills."), "{brief}");
        assert!(publisher.brief(id, 3, "").is_err());
        // Doing it again moves the post instead of adding another.
        let again = publisher
            .attach(id, 0, "explainers/1/film.mp4", "", None, true)
            .expect("again");
        assert_eq!(again, first);
        assert_eq!(publisher.overview().posts.len(), 2);
    }

    #[test]
    fn removing_a_series_keeps_what_is_already_on_youtube() {
        let (_dir, publisher, _) = setup(true);
        let id = publisher.add_series(story()).expect("series");
        publisher
            .attach(id, 0, "explainers/1/film.mp4", "", None, true)
            .expect("one");
        publisher
            .attach(id, 1, "explainers/1/film.mp4", "", None, true)
            .expect("two");
        assert!(publisher.tick(2_000_000));
        publisher.remove_series(id).expect("remove");
        let posts = publisher.overview().posts;
        assert_eq!(posts.len(), 1, "only the sent one stays");
        assert_eq!(posts.first().map(|p| p.state), Some(State::Done));
    }

    #[test]
    fn a_series_and_its_posts_survive_a_restart() {
        let (dir, publisher, _) = setup(true);
        let id = publisher.add_series(story()).expect("series");
        publisher
            .attach(id, 0, "explainers/1/film.mp4", "", None, true)
            .expect("one");
        let account = Arc::new(Account::open(
            &dir.path().join("a.json"),
            Youtube::default(),
        ));
        let again = Publisher::open(
            dir.path(),
            account,
            Arc::new(Fake {
                connected: true,
                fail: Mutex::new(false),
                sent: Mutex::new(vec![]),
            }),
        );
        let seen = again.overview();
        assert_eq!((seen.series.len(), seen.posts.len()), (1, 1));
    }

    #[test]
    fn the_account_file_is_private_and_a_new_client_drops_the_old_sign_in() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir::Dir::new();
        let file = dir.path().join("youtube.json");
        let account = Account::open(&file, Youtube::default());
        let client = Client {
            client_id: "a".into(),
            client_secret: "s".into(),
        };
        account.set_client(client.clone()).expect("client");
        let mode = std::fs::metadata(&file).expect("file").permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        lock(&account.saved).token = Some(Token {
            access: "x".into(),
            expires: 1,
            refresh: "r".into(),
        });
        assert!(account.connected());
        account.set_client(client).expect("same");
        assert!(account.connected(), "the same client keeps its sign-in");
        account
            .set_client(Client {
                client_id: "b".into(),
                client_secret: String::new(),
            })
            .expect("other");
        assert!(!account.connected());
        assert!(
            account
                .set_client(Client {
                    client_id: " ".into(),
                    client_secret: String::new()
                })
                .is_err()
        );
    }

    /// A sign-in waiting for the browser: the account, the folder it keeps its file in, the
    /// loopback address the browser must come back to and the state its answer must carry. A
    /// stand-in for Google's token address answers the code with a token.
    fn sign_in_waiting() -> (Arc<Account>, tempdir::Dir, String, String) {
        let server = tiny_http::Server::http("127.0.0.1:0").expect("bind");
        let port = server.server_addr().to_ip().map_or(0, |a| a.port());
        std::thread::spawn(move || {
            if let Some(request) = server.incoming_requests().next() {
                let _ = request.respond(tiny_http::Response::from_string(
                    r#"{"access_token":"A","expires_in":3600,"refresh_token":"R"}"#,
                ));
            }
        });
        let dir = tempdir::Dir::new();
        let youtube = Youtube::at(
            "http://127.0.0.1:1/up",
            &format!("http://127.0.0.1:{port}/token"),
        );
        let account = Arc::new(Account::open(&dir.path().join("youtube.json"), youtube));
        account
            .set_client(Client {
                client_id: "id".into(),
                client_secret: "s".into(),
            })
            .expect("client");
        let url = account.begin().expect("begin");
        let query = url.split_once('?').map_or("", |(_, q)| q);
        let find = |name: &str| {
            query
                .split('&')
                .filter_map(|p| p.split_once('='))
                .find(|(k, _)| *k == name)
                .map(|(_, v)| oauth::decode(v))
                .unwrap_or_default()
        };
        let redirect = find("redirect_uri");
        let state = find("state");
        let host = redirect.trim_start_matches("http://").to_owned();
        (account, dir, host, state)
    }

    /// What the listener at `host` answers to a request sent in `pieces`, one `pause` after the
    /// other. Once it has answered and hung up, a later piece has nowhere to go.
    fn knock(host: &str, pieces: &[&str], pause: Duration) -> String {
        let mut s = TcpStream::connect(host).expect("connect");
        for (i, piece) in pieces.iter().enumerate() {
            if i > 0 {
                std::thread::sleep(pause);
            }
            let wrote = s.write_all(piece.as_bytes());
            if i == 0 {
                wrote.expect("write");
            }
        }
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    #[test]
    fn the_browser_coming_back_finishes_the_sign_in() {
        let (account, dir, host, state) = sign_in_waiting();
        // A stray request is ignored; the right one signs in. Each goes out in one piece.
        let go = |path: &str| {
            let head = format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n");
            knock(&host, &[&head], Duration::ZERO)
        };
        assert!(go("/favicon.ico").contains("Waiting"));
        assert!(!account.connected());
        assert!(go(&format!("/?code=4%2Fx&state={state}")).contains("Signed in"));
        for _ in 0..50 {
            if account.connected() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(account.connected(), "{:?}", account.problem());
        let saved = std::fs::read_to_string(dir.path().join("youtube.json")).expect("saved");
        assert!(saved.contains("\"refresh\": \"R\""));
    }

    #[test]
    fn a_browser_request_that_comes_in_pieces_is_still_read_whole() {
        let (account, _dir, host, state) = sign_in_waiting();
        // The listener looks every 100 ms, so it meets the first piece alone and has to wait for
        // the rest before it can tell a stray request from the browser's return.
        let first = "GET /?co";
        let rest = format!("de=4%2Fx&state={state} HTTP/1.1\r\nHost: x\r\n\r\n");
        let page = knock(&host, &[first, &rest], Duration::from_millis(350));
        assert!(page.contains("Signed in"), "{page:?}");
        for _ in 0..50 {
            if account.connected() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(account.connected(), "{:?}", account.problem());
    }

    #[test]
    fn what_the_agent_made_waits_for_a_person_before_it_goes() {
        let (dir, publisher, fake) = setup(true);
        let id = publisher.add_series(story()).expect("series");
        std::fs::write(
            dir.path().join("explainers/1/explainer.json"),
            r#"{"lines":["She drills.","She finds a trace."]}"#,
        )
        .expect("lines");
        publisher.making(id, 0, 1).expect("making");
        // Nothing is queued until the film exists; here it does.
        assert!(
            !publisher.tick(2_000_000),
            "the post it makes is not approved"
        );
        let post = publisher.overview().posts.remove(0);
        assert!(!post.approved);
        assert_eq!(post.part, 1);
        assert!(lock(&fake.sent).is_empty());
        let recap = publisher.overview().series.remove(0).parts.remove(0).recap;
        assert_eq!(recap, "She drills. She finds a trace.");
        publisher.approve(post.id).expect("approve");
        assert!(publisher.tick(2_000_000));
        assert_eq!(lock(&fake.sent).len(), 1);
        assert_eq!(publisher.approve(99), Err(Error::Missing));
    }

    #[test]
    fn a_part_without_a_film_is_not_scheduled() {
        let (_dir, publisher, _) = setup(true);
        let id = publisher.add_series(story()).expect("series");
        publisher.making(id, 1, 7).expect("making");
        assert!(!publisher.tick(2_000_000));
        assert!(publisher.overview().posts.is_empty());
        assert_eq!(publisher.making(id, 9, 1), Err(Error::Missing));
    }

    #[test]
    fn writing_a_part_again_drops_the_waiting_post_of_the_old_film_only() {
        let (dir, publisher, _) = setup(true);
        let id = publisher.add_series(story()).expect("series");
        std::fs::create_dir_all(dir.path().join("explainers/2")).expect("dir");
        std::fs::write(dir.path().join("explainers/2/film.mp4"), b"film").expect("film");
        publisher.making(id, 0, 1).expect("first");
        publisher.adopt();
        assert_eq!(publisher.overview().posts.len(), 1);
        publisher.making(id, 0, 2).expect("again");
        assert!(
            publisher.overview().posts.is_empty(),
            "the old film's post is gone"
        );
        publisher.adopt();
        let posts = publisher.overview().posts;
        assert_eq!(posts.len(), 1);
        assert_eq!(
            posts.first().map(|p| p.film.as_str()),
            Some("explainers/2/film.mp4")
        );
        // Once it is out, it stays.
        publisher
            .approve(posts.first().map_or(0, |p| p.id))
            .expect("approve");
        assert!(publisher.tick(2_000_000));
        publisher.making(id, 0, 1).expect("third");
        assert_eq!(publisher.overview().posts.len(), 1, "a sent post is kept");
    }
}

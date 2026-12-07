//! Headless generation, for end-to-end checks and benchmarks.

use std::io::{self, BufRead, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sanggar_api::mcp;
use sanggar_api::server::{HttpRemote, listen};
use sanggar_app::layout::Layout;
use sanggar_app::studio::Studio;
use sanggar_app::system::{free_memory, total_ram};
use sanggar_cli::args::{self, Args};
use sanggar_cli::find_engine;
use sanggar_core::job::State;
use sanggar_core::queue::JobQueue;
use sanggar_engine::client::SdServer;
use sanggar_engine::profile::z_image_turbo_args;
use sanggar_engine::runner::{Host, Request, run};
use sanggar_engine::supervisor::{Launch, Supervisor};
use sanggar_media::file::write_atomically;
use sanggar_models::manifest;
use sanggar_store::queue::SqliteQueue;
use serde_json::Value;

const PROMPT: &str = "A red scooter in front of a small coffee shop, morning light, photograph";

/// Below this share of free memory a run is likely to swap. A rule of thumb, not measured.
const LOW_MEMORY_PERCENT: u8 = 25;

/// Prints progress and writes the images.
struct Console {
    path: PathBuf,
    started: Instant,
    last: Option<State>,
}

impl Host for Console {
    /// Prints a state the first time it is seen; this tool never cancels.
    ///
    /// # Complexity
    /// O(1).
    fn wants_cancel(&mut self, state: State) -> bool {
        if self.last != Some(state) {
            say(&format!(
                "  {:6.1}s {state:?}",
                self.started.elapsed().as_secs_f32()
            ));
            self.last = Some(state);
        }
        false
    }

    /// Writes the first image.
    ///
    /// # Complexity
    /// O(n) in the image size.
    fn save(&mut self, images: &[Vec<u8>]) -> Result<(), String> {
        let image = images.first().ok_or("no image")?;
        write_atomically(&self.path, image).map_err(|e| e.to_string())
    }

    /// Half a second between polls.
    ///
    /// # Complexity
    /// O(1).
    fn pause(&mut self) {
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Writes one line; a closed terminal is not an error worth stopping for.
///
/// # Complexity
/// O(n) in the length of the line.
fn say(line: &str) {
    let _ = writeln!(io::stdout(), "{line}");
}

/// Queues `count` new images, then runs everything waiting, unfinished work first.
///
/// # Complexity
/// O(j p log n) for j jobs run, p polls per job and n jobs ever stored.
fn generate(args: Args) -> Result<(), String> {
    std::fs::create_dir_all(&args.out).map_err(|e| e.to_string())?;
    let launch = Launch {
        program: args.engine.clone(),
        args: z_image_turbo_args(&args.models, args.port),
        log: Some(args.out.join("engine.log")),
        pid_file: Some(args.out.join("engine.pid")),
        startup_timeout: Duration::from_secs(120),
    };
    let base = format!("http://127.0.0.1:{}", args.port);
    let mut engine = SdServer::new(
        &base,
        Supervisor::new(launch),
        total_ram().ok_or("cannot read the amount of memory")?,
    );
    if let Some(free) = free_memory()
        && free < LOW_MEMORY_PERCENT
    {
        say(&format!(
            "warning: only {free}% of memory is free; close other apps or expect a slow run"
        ));
    }
    let text = |e: sanggar_store::queue::Error| format!("{e:?}");
    let mut queue = SqliteQueue::open(&args.db).map_err(text)?;
    queue.recover().map_err(text)?;
    for seed in (42..).take(args.count as usize) {
        let request = Request {
            prompt: PROMPT.into(),
            width: args.size,
            height: args.size,
            steps: 8,
            seed,
            init: None,
            loras: Vec::new(),
        };
        queue.submit(&request).map_err(text)?;
    }
    let mut failures = 0;
    while let Some(id) = queue.start_next().map_err(text)? {
        let request = queue
            .request(id)
            .map_err(text)?
            .ok_or("a queued job has no request")?;
        let mut console = Console {
            path: args.out.join(format!("image-{}.png", id.get())),
            started: Instant::now(),
            last: None,
        };
        say(&format!("job {}", id.get()));
        let end = run(&mut queue, id, &request, &mut engine, &mut console).map_err(text)?;
        say(&format!(
            "  {:6.1}s {end:?} (engine pid {:?})",
            console.started.elapsed().as_secs_f32(),
            engine.pid()
        ));
        failures += u32::from(end != State::Done);
    }
    if failures == 0 {
        Ok(())
    } else {
        Err(format!("{failures} job(s) did not finish"))
    }
}

/// The data folder: `SANGGAR_HOME`, or the usual place on macOS.
///
/// # Complexity
/// O(n) in the length of the path.
fn default_home() -> Option<PathBuf> {
    std::env::var_os("SANGGAR_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            let user = PathBuf::from(std::env::var_os("HOME")?);
            Some(user.join("Library/Application Support/Sanggar"))
        })
}

/// Runs the studio and its page until the process is stopped.
///
/// # Complexity
/// O(1) to start.
fn serve(options: args::Serve) -> Result<(), String> {
    let layout = Layout::new(&options.home);
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("sd-server")));
    let candidates = [
        options.engine,
        std::env::var_os("SANGGAR_ENGINE").map(PathBuf::from),
        beside,
        Some(options.home.join("engine/sd-server")),
    ];
    let program = find_engine(candidates.into_iter().flatten())
        .ok_or("sd-server not found; pass --engine or set SANGGAR_ENGINE")?;
    // The engine only needs a port nobody else is using right now.
    let engine_port = TcpListener::bind("127.0.0.1:0")
        .and_then(|socket| socket.local_addr())
        .map_err(|e| e.to_string())?
        .port();
    let launch = Launch {
        program,
        args: z_image_turbo_args(&layout.models(), engine_port),
        log: Some(options.home.join("engine.log")),
        pid_file: Some(options.home.join("engine.pid")),
        startup_timeout: Duration::from_secs(120),
    };
    let ram = total_ram().ok_or("cannot read the amount of memory")?;
    let base = format!("http://127.0.0.1:{engine_port}");
    let backend = SdServer::new(&base, Supervisor::new(launch), ram);
    std::fs::create_dir_all(&options.home).map_err(|e| e.to_string())?;
    let manifest = manifest::parse(manifest::Z_IMAGE_TURBO)?;
    let studio = Studio::start(layout, manifest, backend, Duration::from_millis(500))
        .map_err(|error| format!("{error:?}"))?;
    let access = options.home.join("api.json");
    let listening = listen(Arc::new(studio), options.port, &access)?;
    // The token travels in the fragment, which browsers never send to a server.
    let url = format!(
        "http://127.0.0.1:{}/#token={}",
        listening.port, listening.token
    );
    say(&format!("Sanggar is at {url}"));
    if options.open {
        Command::new("/usr/bin/open")
            .arg(&url)
            .status()
            .map_err(|e| e.to_string())?;
    }
    loop {
        std::thread::park();
    }
}

/// Speaks MCP on standard input and output, one message per line.
///
/// # Complexity
/// O(m) for m messages, each as [`mcp::respond`] costs.
fn speak_mcp() -> Result<(), String> {
    let home = default_home().ok_or("no home folder")?;
    let mut output = io::stdout();
    for line in io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        // Read the access file each time: the studio may have been restarted.
        let mut remote = Lazy(home.join("api.json"));
        if let Some(answer) = mcp::respond(&line, &mut remote) {
            writeln!(output, "{answer}").map_err(|e| e.to_string())?;
            output.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Connects only when a tool needs the studio, so that MCP starts without it.
struct Lazy(PathBuf);

impl mcp::Remote for Lazy {
    /// Connects and calls.
    ///
    /// # Complexity
    /// O(n) in the sizes of request and answer.
    fn call(&mut self, method: &str, path: &str, body: &Value) -> Result<(u16, Value), String> {
        HttpRemote::from_access(&self.0)?.call(method, path, body)
    }

    /// Waits a second between polls.
    ///
    /// # Complexity
    /// O(1).
    fn pause(&mut self) {
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// Picks the subcommand.
///
/// # Complexity
/// O(n) in the arguments, plus the cost of the subcommand.
fn main() -> ExitCode {
    let mut args = std::env::args().skip(1).peekable();
    let outcome = match args.peek().map(String::as_str) {
        Some("serve") => args::parse_serve(args.skip(1), default_home()).and_then(serve),
        Some("mcp") => speak_mcp(),
        _ => args::parse(args).and_then(generate),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            let _ = writeln!(io::stderr(), "{message}");
            ExitCode::FAILURE
        }
    }
}

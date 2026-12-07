//! Headless generation, for end-to-end checks and benchmarks.

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

use sanggar_cli::args::{self, Args};
use sanggar_core::job::State;
use sanggar_core::queue::JobQueue;
use sanggar_engine::client::SdServer;
use sanggar_engine::governor::free_percent;
use sanggar_engine::profile::z_image_turbo_args;
use sanggar_engine::runner::{Host, Request, run};
use sanggar_engine::supervisor::{Launch, Supervisor};
use sanggar_media::file::write_atomically;
use sanggar_store::queue::SqliteQueue;

const PROMPT: &str = "A red scooter in front of a small coffee shop, morning light, photograph";

/// Below this share of free memory a run is likely to swap. A rule of thumb, not measured.
const LOW_MEMORY_PERCENT: u8 = 25;

/// The output of a system command.
///
/// # Complexity
/// O(n) in the size of the output.
fn output_of(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    String::from_utf8(output.stdout).ok()
}

/// Physical memory in bytes.
///
/// # Complexity
/// O(1).
fn total_ram() -> Result<u64, String> {
    output_of("/usr/sbin/sysctl", &["-n", "hw.memsize"])
        .and_then(|text| text.trim().parse().ok())
        .ok_or_else(|| "cannot read the amount of memory".to_owned())
}

/// Share of memory still free, when macOS can tell.
///
/// # Complexity
/// O(1).
fn free_memory() -> Option<u8> {
    output_of("/usr/bin/memory_pressure", &["-Q"]).and_then(|text| free_percent(&text))
}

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
    let mut engine = SdServer::new(&base, Supervisor::new(launch), total_ram()?);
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

/// Parses the options and generates.
///
/// # Complexity
/// O(j p log n), as in [`generate`].
fn main() -> ExitCode {
    match args::parse(std::env::args().skip(1)).and_then(generate) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            let _ = writeln!(io::stderr(), "{message}");
            ExitCode::FAILURE
        }
    }
}

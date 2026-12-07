//! Pieces of the headless `sanggar` command.

pub mod args;

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sanggar_api::server::listen;
use sanggar_app::layout::Layout;
use sanggar_app::studio::Studio;
use sanggar_app::system::total_ram;
use sanggar_engine::client::SdServer;
use sanggar_engine::profile::z_image_turbo_args;
use sanggar_engine::supervisor::{Launch, Supervisor};
use sanggar_models::manifest;

/// The data folder: `SANGGAR_HOME`, or the usual place on macOS.
///
/// # Complexity
/// O(n) in the length of the path.
pub fn default_home() -> Option<PathBuf> {
    std::env::var_os("SANGGAR_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            let user = PathBuf::from(std::env::var_os("HOME")?);
            Some(user.join("Library/Application Support/Sanggar"))
        })
}

/// A launched studio.
pub struct Launched {
    /// The address of its page, token included.
    pub url: String,
    /// For shutting down.
    pub studio: Arc<Studio>,
}

/// Starts the studio under `home` and serves its page.
///
/// The engine is `engine`, `SANGGAR_ENGINE`, `sd-server` beside this program, or
/// `home/engine/sd-server`.
///
/// # Complexity
/// O(log n) in the number of jobs ever stored.
pub fn launch(home: &Path, engine: Option<PathBuf>, port: u16) -> Result<Launched, String> {
    let layout = Layout::new(home);
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("sd-server")));
    let candidates = [
        engine,
        std::env::var_os("SANGGAR_ENGINE").map(PathBuf::from),
        beside,
        Some(home.join("engine/sd-server")),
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
        log: Some(home.join("engine.log")),
        pid_file: Some(home.join("engine.pid")),
        startup_timeout: Duration::from_secs(120),
    };
    let ram = total_ram().ok_or("cannot read the amount of memory")?;
    let base = format!("http://127.0.0.1:{engine_port}");
    let backend = SdServer::new(&base, Supervisor::new(launch), ram);
    std::fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let manifest = manifest::parse(manifest::Z_IMAGE_TURBO)?;
    let studio = Studio::start(layout, manifest, backend, Duration::from_millis(500))
        .map_err(|error| format!("{error:?}"))?;
    let studio = Arc::new(studio);
    let listening = listen(Arc::clone(&studio), port, &home.join("api.json"))?;
    // The token travels in the fragment, which browsers never send to a server.
    let url = format!(
        "http://127.0.0.1:{}/#token={}",
        listening.port, listening.token
    );
    Ok(Launched { url, studio })
}

/// The first candidate that is a file.
///
/// # Complexity
/// O(c) for c candidates.
pub fn find_engine(candidates: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    candidates.into_iter().find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_first_engine_that_exists() {
        let here = std::env::current_exe().unwrap();
        let found = find_engine([PathBuf::from("/nope"), here.clone()]);
        assert_eq!(found, Some(here));
        assert_eq!(find_engine([std::env::temp_dir()]), None);
    }
}

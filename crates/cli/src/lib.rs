//! Pieces of the headless `sanggar` command.

pub mod args;

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use sanggar_api::server::listen;
use sanggar_app::layout::Layout;
use sanggar_app::studio::{Catalog, Studio};
use sanggar_app::system::total_ram;
use sanggar_engine::client::SdServer;
use sanggar_engine::profile::{wan_animate_args, wan_draft_args, z_image_turbo_args};
use sanggar_engine::router::Router;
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
    // Without an engine the studio still opens, and Setup says where to put one.
    let program = find_engine(candidates.into_iter().flatten())
        .unwrap_or_else(|| home.join("engine/sd-server"));
    let ram = total_ram().ok_or("cannot read the amount of memory")?;
    let video = manifest::parse(manifest::WAN_DRAFT_VIDEO)?;
    let video_models = layout.models().join(video.folder());
    // Both engines record their process in one file: only one of them ever runs, and either
    // can then end what a killed application left behind.
    let engine_at = |args: &dyn Fn(u16) -> Vec<String>| -> Result<SdServer, String> {
        // A port nobody else is using right now.
        let port = TcpListener::bind("127.0.0.1:0")
            .and_then(|socket| socket.local_addr())
            .map_err(|e| e.to_string())?
            .port();
        let launch = Launch {
            program: program.clone(),
            args: args(port),
            log: Some(home.join("engine.log")),
            pid_file: Some(home.join("engine.pid")),
            startup_timeout: Duration::from_secs(120),
        };
        let base = format!("http://127.0.0.1:{port}");
        Ok(SdServer::new(&base, Supervisor::new(launch), ram))
    };
    let backend = Router::new(
        engine_at(&|port| z_image_turbo_args(&layout.models(), port))?,
        engine_at(&|port| wan_draft_args(&video_models, port))?,
        engine_at(&|port| wan_animate_args(&video_models, port))?,
    );
    std::fs::create_dir_all(home).map_err(|e| e.to_string())?;
    let catalog = Catalog {
        still: manifest::parse(manifest::Z_IMAGE_TURBO)?,
        video: Some(video),
        animate: Some(manifest::parse(manifest::WAN_ANIMATE)?),
    };
    let studio = Studio::start(layout, catalog, backend, Duration::from_millis(500))
        .map_err(|error| format!("{error:?}"))?;
    studio.engine_is(program.clone());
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

//! The desktop window: starts the studio in-process and shows its page.

use std::sync::OnceLock;

use sanggar_cli::{default_home, launch, Launched};
use tauri::{Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};

/// Kept to release the engine when the application exits.
static STUDIO: OnceLock<Launched> = OnceLock::new();

/// Starts the studio with the engine bundled in the application.
///
/// # Complexity
/// O(log n) in the number of jobs ever stored.
fn start(app: &tauri::App) -> Result<String, String> {
    let home = default_home().ok_or("no home folder")?;
    let engine = app
        .path()
        .resource_dir()
        .map_err(|e| e.to_string())?
        .join("sd-server");
    // Port 0: the window learns the port, so any free one will do.
    let launched = launch(&home, engine.is_file().then_some(engine), 0)?;
    Ok(STUDIO.get_or_init(|| launched).url.clone())
}

/// Runs the application.
///
/// # Complexity
/// O(1) apart from the event loop.
fn main() {
    let built = tauri::Builder::default()
        .setup(|app| {
            let (url, failure) = match start(app) {
                Ok(url) => (WebviewUrl::External(url.parse()?), String::new()),
                Err(why) => (
                    WebviewUrl::App("index.html".into()),
                    format!("window.failure = {};", serde_json::json!(why)),
                ),
            };
            WebviewWindowBuilder::new(app, "main", url)
                .title("Sanggar")
                .inner_size(1100.0, 860.0)
                .initialization_script(&failure)
                .build()?;
            Ok(())
        })
        .build(tauri::generate_context!());
    match built {
        Ok(app) => app.run(|_, event| {
            if let (RunEvent::Exit, Some(launched)) = (event, STUDIO.get()) {
                launched.studio.shutdown();
            }
        }),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}

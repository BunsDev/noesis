//! Noesis Editor: a Tauri shell over the Noesis core.
//!
//! The interface in `../ui` has one way to reach the host: the `noesis`
//! command below. Every operation it accepts lives in [`engine`].

pub mod engine;
mod files;

use engine::Engine;
use serde_json::{Value, json};
use tauri::Manager;

#[tauri::command]
async fn noesis(
    engine: tauri::State<'_, std::sync::Arc<Engine>>,
    op: String,
    input: Value,
) -> Result<Value, Value> {
    // Analysis can occupy a solver for several seconds. Leave the async
    // executor and the ledger free for previews and independent requests.
    if op == "export"
        || op == "analyze"
        || noesis_core::authoring::supports(&op)
        || op.starts_with("project")
    {
        let engine = engine.inner().clone();
        return tauri::async_runtime::spawn_blocking(move || engine.dispatch(&op, &input))
            .await
            .map_err(|_| json!({"phase":"analysis","message":"Analysis task stopped"}))?
            .map_err(|d| json!(d));
    }
    if op == "about" {
        // One line per interface start, so a terminal shows the WebView reached the host.
        eprintln!(
            "Noesis Editor  interface connected  ledger {}",
            engine.ledger()
        );
    }
    engine.dispatch(&op, &input).map_err(|d| json!(d))
}

/// Open the ledger, then launch the local interface.
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            // NOESIS_DB selects a ledger exactly as it does for the CLI. Without it the
            // editor keeps its own ledger in the application data directory.
            let ledger = match std::env::var("NOESIS_DB") {
                Ok(path) if !path.is_empty() => path,
                _ => app
                    .path()
                    .app_data_dir()?
                    .join("ledger.sqlite")
                    .to_string_lossy()
                    .into_owned(),
            };
            // Not every Linux session defines a downloads folder. Fall back to one under home,
            // which the first export creates.
            let exports = app
                .path()
                .download_dir()
                .or_else(|_| app.path().home_dir().map(|home| home.join("Downloads")))?;
            let exports = std::env::var_os("NOESIS_EXPORTS")
                .map(std::path::PathBuf::from)
                .unwrap_or(exports);
            let projects = std::env::var_os("NOESIS_PROJECTS")
                .map(std::path::PathBuf::from)
                .unwrap_or(app.path().home_dir()?.join("Noesis Projects"));
            app.manage(std::sync::Arc::new(Engine::open_with_projects(
                &ledger, exports, projects,
            )?));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![noesis])
        .run(tauri::generate_context!())
        .expect("failed to launch Noesis Editor");
}

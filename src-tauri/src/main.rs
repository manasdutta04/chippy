//! The app shell for M1: a tray menu and nothing else.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod store;
mod system;
mod tray;

use std::{process::ExitCode, time::Duration};

use chippy_net::{Config, Network};
use chippy_sync::{Status, Sync};
use tauri::{AppHandle, Manager, RunEvent, async_runtime};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use tokio::time::timeout;

/// Long enough to tell the other laptops, short enough not to hold up a shutdown.
const GOODBYE: Duration = Duration::from_secs(2);

fn main() -> ExitCode {
    let app = tauri::Builder::default()
        // First, so a second copy stops before it touches anything.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            tell(
                app,
                "Chippy is already running. Look for it in the menu bar or tray.",
            );
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            store::start_log(app.handle());
            system::stay_awake();
            tray::create(app.handle())?;
            let handle = app.handle().clone();
            async_runtime::spawn(async move {
                if let Err(error) = start(&handle).await {
                    tracing::error!(%error, "could not start");
                    handle
                        .dialog()
                        .message(format!("Chippy could not start: {error}."))
                        .title("Chippy")
                        .kind(MessageDialogKind::Error)
                        .show(move |_| handle.exit(1));
                }
            });
            Ok(())
        })
        .build(tauri::generate_context!());
    match app {
        Ok(app) => {
            app.run(|_, event| {
                // There are no windows, so only the menu may end the app.
                if let RunEvent::ExitRequested {
                    code: None, api, ..
                } = event
                {
                    api.prevent_exit();
                }
            });
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("Chippy could not start: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn start(
    app: &AppHandle,
) -> Result<(), Box<dyn std::error::Error + Send + std::marker::Sync>> {
    let peers = store::load_peers(app);
    let config = Config {
        secret_key: store::secret_key()?,
        name: system::laptop_name(),
        peers: peers.clone(),
        network: Network::Everywhere,
    };
    let handle = app.clone();
    let saver = store::PeerSaver::new(app, peers);
    let sync = Sync::start(config, move |status| {
        if let Status::Peers(peers) = &status {
            saver.save(peers);
        }
        tray::update(&handle, status);
    })
    .await?;
    app.manage(sync);
    tray::ready(app);
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "started");
    Ok(())
}

/// Shows a short message with an OK button.
fn tell(app: &AppHandle, message: impl Into<String>) {
    app.dialog().message(message).title("Chippy").show(|_| {});
}

fn quit(app: &AppHandle) {
    let app = app.clone();
    async_runtime::spawn(async move {
        if let Some(sync) = app.try_state::<Sync>() {
            let _ = timeout(GOODBYE, sync.close()).await;
        }
        app.exit(0);
    });
}

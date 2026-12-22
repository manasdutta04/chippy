//! The app shell: the tray icon and its menu, the panel, and a window for adding a laptop.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod flavours;
mod pairing;
mod panel;
mod paste;
mod place;
mod privacy;
mod store;
mod system;
mod tray;

use std::{process::ExitCode, time::Duration};

use chippy_net::{Config, Network};
use chippy_sync::{Status, Sync};
use tauri::{AppHandle, Manager, RunEvent, WindowEvent, async_runtime};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use tokio::time::timeout;

/// Long enough to tell the other laptops, short enough not to hold up a shutdown.
const GOODBYE: Duration = Duration::from_secs(2);

fn main() -> ExitCode {
    let app = tauri::Builder::default()
        // First, so a second copy stops before it touches anything.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            // Windows 11 hides new tray icons, so people look for Chippy in the Start menu.
            panel::show(app, place::Anchor::Centre);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            store::start_log(app.handle());
            system::stay_awake();
            paste::watch();
            flavours::load(app.handle());
            app.manage(pairing::Pairing::new());
            app.manage(panel::Panel::new());
            tray::create(app.handle())?;
            panel::create(app.handle())?;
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
        .on_window_event(|window, event| match (window.label(), event) {
            (pairing::WINDOW, WindowEvent::Destroyed) => pairing::closed(window.app_handle()),
            (panel::WINDOW, WindowEvent::Focused(false)) => {
                panel::lost_focus(window.app_handle());
            }
            // Alt+F4 would otherwise close the panel for good.
            (panel::WINDOW, WindowEvent::CloseRequested { api, .. }) => {
                api.prevent_close();
                panel::hide(window.app_handle(), true);
            }
            _ => {}
        })
        // Each one also has to be listed in build.rs and allowed in a capability.
        .invoke_handler(tauri::generate_handler![
            pairing::watch_pairing,
            pairing::start_pairing,
            pairing::close_pairing,
            pairing::join_nearby,
            pairing::copy_invitation,
            pairing::accept_invitation,
            panel::watch_panel,
            panel::set_panel_height,
            panel::hide_panel,
            panel::read_clip,
            panel::copy_clip,
            panel::paste_clip,
            panel::remove_clip,
            panel::undo_remove,
            panel::set_paused,
            panel::dismiss_too_large,
            panel::add_laptop,
            panel::quit_chippy,
        ])
        .build(tauri::generate_context!());
    match app {
        Ok(app) => {
            app.run(|_, event| {
                // Chippy keeps running without a window. Only the menu may end it.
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
    let rules = privacy::load(app);
    let config = Config {
        secret_key: store::secret_key()?,
        name: system::laptop_name(),
        peers: peers.clone(),
        paused: rules.paused,
        network: Network::Everywhere,
    };
    let handle = app.clone();
    let saver = store::PeerSaver::new(app, peers);
    let me = config.secret_key.public();
    let sync = Sync::start(config, rules, move |status| {
        if let Status::Peers(peers) = &status {
            saver.save(peers);
            // First, so that everything below shows the same colours.
            flavours::update(&handle, me, peers);
        }
        tray::update(&handle, &status);
        pairing::update(&handle, &status);
        panel::update(&handle, &status);
    })
    .await?;
    app.manage(sync);
    tray::ready(app);
    panel::ready(app, me);
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "started");
    Ok(())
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

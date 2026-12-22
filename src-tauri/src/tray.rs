//! The tray icon and its menu.

use std::sync::{Mutex, PoisonError};

use chippy_net::{EndpointId, PeerStatus, Reach};
use chippy_sync::{Status, Sync};
use tauri::{
    AppHandle, Manager, async_runtime, include_image,
    menu::{Menu, MenuBuilder, MenuEvent, MenuItemBuilder, SubmenuBuilder},
    tray::TrayIconBuilder,
};

use crate::{quit, tell};

const TRAY: &str = "chippy";
const COPY_TICKET: &str = "copy-ticket";
const PAIR: &str = "pair";
const QUIT: &str = "quit";
const UNPAIR: &str = "unpair:";

/// What the menu shows.
#[derive(Default)]
struct View {
    ready: bool,
    blocked: bool,
    peers: Vec<PeerStatus>,
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    app.manage(Mutex::new(View::default()));
    let tray = TrayIconBuilder::with_id(TRAY)
        .tooltip("Chippy")
        .menu(&menu(app, &View::default())?)
        .show_menu_on_left_click(true)
        .on_menu_event(on_click);
    // macOS recolours the plain mark to suit the menu bar. Windows does not, so there the mark
    // sits on a tile that shows up on a light or dark taskbar.
    let tray = if cfg!(target_os = "macos") {
        tray.icon_templated(include_image!("icons/tray-macos.png"))
    } else {
        tray.icon(include_image!("icons/tray-windows.png"))
    };
    tray.build(app)?;
    Ok(())
}

pub fn ready(app: &AppHandle) {
    change(app, |view| view.ready = true);
}

pub fn update(app: &AppHandle, status: Status) {
    change(app, |view| match status {
        Status::Peers(peers) => view.peers = peers,
        Status::ClipboardBlocked(blocked) => view.blocked = blocked,
    });
}

fn change(app: &AppHandle, edit: impl FnOnce(&mut View)) {
    let state = app.state::<Mutex<View>>();
    let mut view = state.lock().unwrap_or_else(PoisonError::into_inner);
    edit(&mut view);
    let (menu, tooltip) = (menu(app, &view), tooltip(&view));
    // Changing the tray waits for the main thread, which may be waiting for the view.
    drop(view);
    let Some(tray) = app.tray_by_id(TRAY) else {
        return;
    };
    let result = menu
        .and_then(|menu| tray.set_menu(Some(menu)))
        .and_then(|()| tray.set_tooltip(Some(tooltip)));
    if let Err(error) = result {
        tracing::warn!(%error, "could not update the menu");
    }
}

fn menu(app: &AppHandle, view: &View) -> tauri::Result<Menu<tauri::Wry>> {
    let mut menu = MenuBuilder::new(app);
    for line in status_lines(view) {
        menu = menu.item(&MenuItemBuilder::new(line).enabled(false).build(app)?);
    }
    let item = |id: &str, text: &str| {
        MenuItemBuilder::with_id(id, text)
            .enabled(view.ready)
            .build(app)
    };
    menu = menu
        .separator()
        .item(&item(COPY_TICKET, "Copy a pairing ticket")?)
        .item(&item(PAIR, "Pair with the copied ticket")?);
    if !view.peers.is_empty() {
        let mut unpair = SubmenuBuilder::new(app, "Unpair");
        for PeerStatus { peer, .. } in &view.peers {
            unpair = unpair.text(format!("{UNPAIR}{}", peer.id), escape(&peer.name));
        }
        menu = menu.item(&unpair.build()?);
    }
    menu.separator().text(QUIT, "Quit Chippy").build()
}

fn status_lines(view: &View) -> Vec<String> {
    let mut lines = Vec::new();
    if view.blocked {
        lines.push("Chippy is not allowed to read the clipboard".into());
        lines.push("Change this in System Settings, Privacy & Security".into());
    }
    if !view.ready {
        lines.push("Starting…".into());
    } else if view.peers.is_empty() {
        lines.push("No laptop paired yet".into());
    }
    lines.extend(view.peers.iter().map(|PeerStatus { peer, reach }| {
        let reach = match reach {
            Reach::Offline => "not connected",
            Reach::Direct => "connected",
            Reach::Relayed => "connected (indirect)",
        };
        format!("{}: {reach}", peer.name)
    }));
    lines.iter().map(|line| escape(line)).collect()
}

/// A single `&` in a menu marks a shortcut letter.
fn escape(text: &str) -> String {
    text.replace('&', "&&")
}

fn tooltip(view: &View) -> String {
    let connected: Vec<_> = view
        .peers
        .iter()
        .filter(|status| status.reach != Reach::Offline)
        .map(|status| status.peer.name.as_str())
        .collect();
    if connected.is_empty() {
        "Chippy: not connected".into()
    } else {
        // Windows shows at most 127 characters.
        let text = format!("Chippy: connected to {}", connected.join(", "));
        text.chars().take(120).collect()
    }
}

fn on_click(app: &AppHandle, event: MenuEvent) {
    let id = event.id().as_ref();
    if id == QUIT {
        quit(app);
        return;
    }
    let Some(sync) = app.try_state::<Sync>() else {
        return;
    };
    let (app, sync) = (app.clone(), sync.inner().clone());
    match id {
        COPY_TICKET => {
            async_runtime::spawn(async move {
                match sync.copy_ticket().await {
                    Ok(()) => tell(
                        &app,
                        "Ticket copied. Send it to your other laptop, copy it there, then choose \
                         “Pair with the copied ticket”. It works once, for 10 minutes. Anyone who \
                         has it can pair, so send it privately.",
                    ),
                    Err(error) => tell(&app, format!("No ticket was made: {error}.")),
                }
            });
        }
        PAIR => {
            async_runtime::spawn(async move {
                match sync.pair_with_copied_ticket().await {
                    Ok(peer) => tell(&app, format!("Paired with {}.", peer.name)),
                    Err(error) => tell(&app, format!("Not paired: {error}.")),
                }
            });
        }
        _ => {
            let peer = id.strip_prefix(UNPAIR).map(str::parse::<EndpointId>);
            if let Some(Ok(peer)) = peer {
                sync.remove(peer);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use chippy_net::{Peer, SecretKey};

    use super::*;

    #[test]
    fn the_menu_says_who_is_connected() {
        let status = |name: &str, reach| PeerStatus {
            peer: Peer {
                id: SecretKey::generate().public(),
                name: name.into(),
            },
            reach,
        };
        let mut view = View::default();
        assert_eq!(status_lines(&view), ["Starting…"]);
        view.ready = true;
        assert_eq!(status_lines(&view), ["No laptop paired yet"]);
        assert_eq!(tooltip(&view), "Chippy: not connected");
        view.peers = vec![status("R&D", Reach::Direct), status("Old", Reach::Offline)];
        assert_eq!(
            status_lines(&view),
            ["R&&D: connected", "Old: not connected"]
        );
        assert_eq!(tooltip(&view), "Chippy: connected to R&D");
    }
}

//! The tray icon and its menu.

use std::{
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use chippy_net::{PeerStatus, Reach};
use chippy_sync::{App, Rules, Status, Sync};
use tauri::{
    AppHandle, Manager, async_runtime,
    image::Image,
    include_image,
    menu::{Menu, MenuBuilder, MenuEvent, MenuItemBuilder, SubmenuBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tokio::time::sleep;

use crate::{
    pairing, panel,
    place::{Anchor, Rect},
    privacy, quit, system,
};

const TRAY: &str = "chippy";
const ADD: &str = "add";
const QUIT: &str = "quit";
const UNPAIR: &str = "unpair:";
const PAUSE: &str = "pause";
const RESUME: &str = "resume";
const IGNORE: &str = "ignore:";
const STOP_IGNORING: &str = "stop ignoring:";

/// How soon to look again whether an open menu has closed.
const MENU_CHECK: Duration = Duration::from_millis(50);
/// How long the icon stays filled in after a clip arrives.
const PULSE: Duration = Duration::from_millis(600);

/// What the menu shows.
#[derive(Clone, Default, PartialEq)]
struct View {
    ready: bool,
    blocked: bool,
    peers: Vec<PeerStatus>,
    rules: Rules,
    /// Where the last copy on this laptop came from.
    copied_from: Option<App>,
    /// The clipboard holds a copy that is over the limit.
    too_large: bool,
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    app.manage(Mutex::new(View::default()));
    let tray = TrayIconBuilder::with_id(TRAY)
        .tooltip("Chippy")
        .menu(&menu(app, &View::default())?)
        // A click opens the panel. The menu is for the other mouse button.
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect,
                ..
            } = event
            {
                let (position, size) = (rect.position.to_physical(1.0), rect.size.to_physical(1.0));
                let icon = Rect {
                    x: position.x,
                    y: position.y,
                    width: size.width,
                    height: size.height,
                };
                panel::toggle(tray.app_handle(), Anchor::Icon(icon));
            }
        })
        .on_menu_event(on_click);
    let tray = if cfg!(target_os = "macos") {
        tray.icon_templated(icon(false))
    } else {
        tray.icon(icon(false))
    };
    tray.build(app)?;
    Ok(())
}

/// macOS recolours the plain mark to suit the menu bar. Windows does not, so there the mark
/// sits on a tile that shows up on a light or dark taskbar.
fn icon(is_filled: bool) -> Image<'static> {
    match (cfg!(target_os = "macos"), is_filled) {
        (true, false) => include_image!("icons/tray-macos.png"),
        (true, true) => include_image!("icons/tray-macos-filled.png"),
        (false, false) => include_image!("icons/tray-windows.png"),
        (false, true) => include_image!("icons/tray-windows-filled.png"),
    }
}

/// Fills the icon in for a moment, to say that a clip arrived. No sound and no notification.
pub fn pulse(app: &AppHandle) {
    static IS_PULSING: AtomicBool = AtomicBool::new(false);
    if IS_PULSING.swap(true, Ordering::Relaxed) {
        return;
    }
    let app = app.clone();
    async_runtime::spawn(async move {
        for is_filled in [true, false] {
            if let Some(tray) = app.tray_by_id(TRAY)
                && let Err(error) = tray.set_icon(Some(icon(is_filled)))
            {
                tracing::warn!(%error, "could not change the icon");
            }
            if is_filled {
                sleep(PULSE).await;
            }
        }
        IS_PULSING.store(false, Ordering::Relaxed);
    });
}

pub fn ready(app: &AppHandle) {
    change(app, |view| view.ready = true);
}

pub fn update(app: &AppHandle, status: &Status) {
    match status {
        Status::Peers(peers) => change(app, |view| view.peers.clone_from(peers)),
        Status::ClipboardBlocked(blocked) => change(app, |view| view.blocked = *blocked),
        Status::Copied { from, too_large } => change(app, |view| {
            view.copied_from.clone_from(from);
            view.too_large = *too_large;
        }),
        Status::Received | Status::Chosen => change(app, |view| view.too_large = false),
        Status::History(_) | Status::Nearby(_) | Status::Paired(_) | Status::CodeLocked => {}
    }
}

pub fn show_rules(app: &AppHandle, rules: &Rules) {
    change(app, |view| view.rules.clone_from(rules));
}

fn change(app: &AppHandle, edit: impl FnOnce(&mut View)) {
    let state = app.state::<Mutex<View>>();
    let mut view = state.lock().unwrap_or_else(PoisonError::into_inner);
    let before = view.clone();
    edit(&mut view);
    // Most copies change nothing here.
    if *view == before {
        return;
    }
    drop(view);
    draw_soon(app);
}

/// Menus can only be made on the main thread. Drawing there, from whatever the view is by then,
/// means nobody waits for that thread and the last change always shows.
fn draw_soon(app: &AppHandle) {
    let handle = app.clone();
    if let Err(error) = app.run_on_main_thread(move || draw(&handle)) {
        tracing::warn!(%error, "could not update the menu");
    }
}

fn draw(app: &AppHandle) {
    static IS_WAITING: AtomicBool = AtomicBool::new(false);
    if system::is_menu_in_use() {
        if !IS_WAITING.swap(true, Ordering::Relaxed) {
            let app = app.clone();
            async_runtime::spawn(async move {
                sleep(MENU_CHECK).await;
                IS_WAITING.store(false, Ordering::Relaxed);
                draw_soon(&app);
            });
        }
        return;
    }
    let state = app.state::<Mutex<View>>();
    let view = state.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let Some(tray) = app.tray_by_id(TRAY) else {
        return;
    };
    let result = menu(app, &view)
        .and_then(|menu| tray.set_menu(Some(menu)))
        .and_then(|()| tray.set_tooltip(Some(tooltip(&view))));
    if let Err(error) = result {
        tracing::warn!(%error, "could not update the menu");
    }
}

fn menu(app: &AppHandle, view: &View) -> tauri::Result<Menu<tauri::Wry>> {
    let mut menu = MenuBuilder::new(app);
    for line in status_lines(view) {
        menu = menu.item(&MenuItemBuilder::new(line).enabled(false).build(app)?);
    }
    menu = menu.separator();
    for (id, text) in privacy_items(view) {
        let item = MenuItemBuilder::with_id(id, text).enabled(view.ready);
        menu = menu.item(&item.build(app)?);
    }
    let add = MenuItemBuilder::with_id(ADD, "Add a laptop")
        .enabled(view.ready)
        .build(app)?;
    menu = menu.separator().item(&add);
    if !view.peers.is_empty() {
        let mut unpair = SubmenuBuilder::new(app, "Unpair");
        for PeerStatus { peer, .. } in &view.peers {
            unpair = unpair.text(format!("{UNPAIR}{}", peer.id), escape(&peer.name));
        }
        menu = menu.item(&unpair.build()?);
    }
    menu.separator().text(QUIT, "Quit Chippy").build()
}

/// IDs and texts of the items for pausing and for ignoring the app that was last copied from.
fn privacy_items(view: &View) -> Vec<(String, String)> {
    let (id, text) = if view.rules.paused {
        (RESUME, "Resume sync")
    } else {
        (PAUSE, "Pause sync")
    };
    let mut items = vec![(id.into(), text.into())];
    if let Some(from) = &view.copied_from {
        let name = escape(from.name());
        items.push(if view.rules.ignores(from) {
            let id = format!("{STOP_IGNORING}{}", from.id());
            (id, format!("Stop ignoring {name}"))
        } else {
            let id = format!("{IGNORE}{}", from.id());
            (id, format!("Ignore copies from {name}"))
        });
    }
    items
}

fn status_lines(view: &View) -> Vec<String> {
    let mut lines = Vec::new();
    if view.blocked {
        lines.push("Chippy is not allowed to read the clipboard".into());
        lines.push("Change this in System Settings, Privacy & Security".into());
    }
    if !view.ready {
        lines.push("Starting…".into());
    } else if view.rules.paused {
        // Nothing is connected now, so there is no more to say.
        lines.push("Sync is paused. Nothing you copy is being shared.".into());
        return lines;
    } else if view.peers.is_empty() {
        lines.push("No laptop paired yet".into());
    }
    lines.extend(view.peers.iter().map(|PeerStatus { peer, reach }| {
        let reach = match reach {
            Reach::Offline => "not connected",
            Reach::Connecting => "connecting",
            Reach::Direct => "connected",
            Reach::Relayed => "connected (indirect)",
        };
        format!("{}: {reach}", peer.name)
    }));
    if view.too_large && !view.peers.is_empty() {
        lines.push("This clip is too large to sync. It’s still on this laptop.".into());
    }
    lines.iter().map(|line| escape(line)).collect()
}

/// A single `&` in a menu marks a shortcut letter.
fn escape(text: &str) -> String {
    text.replace('&', "&&")
}

fn tooltip(view: &View) -> String {
    if view.rules.paused {
        return "Chippy: paused".into();
    }
    let connected: Vec<_> = view
        .peers
        .iter()
        .filter(|status| status.reach.is_connected())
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
    match event.id().as_ref() {
        QUIT => quit(app),
        ADD => pairing::open(app),
        PAUSE => privacy::change(app, |rules| rules.paused = true),
        RESUME => privacy::change(app, |rules| rules.paused = false),
        id => {
            if let Some(peer) = id.strip_prefix(UNPAIR) {
                if let (Ok(peer), Some(sync)) = (peer.parse(), app.try_state::<Sync>()) {
                    sync.remove(peer);
                }
            } else if let Some(id) = id.strip_prefix(IGNORE) {
                set_ignored(app, id, true);
            } else if let Some(id) = id.strip_prefix(STOP_IGNORING) {
                set_ignored(app, id, false);
            }
        }
    }
}

fn set_ignored(app: &AppHandle, id: &str, ignored: bool) {
    let state = app.state::<Mutex<View>>();
    let view = state.lock().unwrap_or_else(PoisonError::into_inner);
    // Something may have been copied from another app while the menu was open.
    let from = view.copied_from.clone().filter(|from| from.id() == id);
    let from = from.unwrap_or_else(|| App::new(id, ""));
    privacy::change(app, move |rules| rules.set_ignored(&from, ignored));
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

        view.too_large = true;
        let lines = status_lines(&view);
        assert_eq!(lines.len(), 3);
        assert!(lines[2].contains("too large to sync"));
        view.rules.paused = true;
        assert_eq!(
            status_lines(&view),
            ["Sync is paused. Nothing you copy is being shared."]
        );
        assert_eq!(tooltip(&view), "Chippy: paused");
    }

    #[test]
    fn the_menu_offers_to_ignore_the_app_last_copied_from() {
        let mut view = View::default();
        let texts = |view: &View| -> Vec<String> {
            privacy_items(view).into_iter().map(|item| item.1).collect()
        };
        assert_eq!(texts(&view), ["Pause sync"]);
        view.copied_from = Some(App::new("Notes.exe", "R&D Notes"));
        assert_eq!(
            texts(&view),
            ["Pause sync", "Ignore copies from R&&D Notes"]
        );
        assert_eq!(privacy_items(&view)[1].0, "ignore:notes.exe");
        view.copied_from = Some(App::new("KeePassXC.exe", "KeePassXC"));
        view.rules.paused = true;
        assert_eq!(texts(&view), ["Resume sync", "Stop ignoring KeePassXC"]);
    }
}

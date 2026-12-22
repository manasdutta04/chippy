//! The panel: its window, what it shows, and the commands it may call.

use std::{
    mem,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use chippy_core::{Body, Clip, ClipKey, Kind, Look, Time};
use chippy_net::{EndpointId, PeerStatus, Reach, now};
use chippy_sync::{Rules, Status, Sync};
use serde::Serialize;
use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, async_runtime, ipc::Channel,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tokio::time::sleep;

use crate::{
    flavours::{self, Flavour, Flavours},
    pairing,
    paste::{self, Target},
    place::{Anchor, Display, MAX_HEIGHT, Rect, WIDTH},
    privacy, quit, system, tray,
};

/// Also named in `capabilities/panel.json`, which lists what the window may do.
pub const WINDOW: &str = "panel";

/// How long the panel takes to fade out. The same as `--panel-close` in `tokens.css`.
const CLOSE: Duration = Duration::from_millis(80);
/// A click on the icon while the panel is open first takes the focus away, which closes it.
/// The same click must not open it again.
const SAME_CLICK: Duration = Duration::from_millis(400);
/// Far more than the panel ever asks for.
const MOST_CHARS: usize = 100_000;

/// What the panel shows. The same as `PanelState` in `src/core/types.ts`.
#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    platform: &'static str,
    this_laptop: ThisLaptop,
    laptops: Vec<Laptop>,
    clips: Vec<Chip>,
    paused: bool,
    clipboard_blocked: bool,
    /// Nothing notices this yet.
    firewall_blocked: bool,
    show_too_large: bool,
    shortcut: Keys,
    shortcut_problem: Option<ShortcutProblem>,
    update: Update,
    /// Adding a laptop has a window of its own.
    pairing: NoPairing,
}

#[derive(Clone, PartialEq, Serialize)]
struct ThisLaptop {
    name: String,
    flavour: Flavour,
}

#[derive(Clone, PartialEq, Serialize)]
struct Laptop {
    id: String,
    name: String,
    flavour: Flavour,
    connection: &'static str,
}

/// One row. Holds a preview of what was copied, so it never gets a `Debug`.
#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Chip {
    id: String,
    kind: &'static str,
    preview: Option<String>,
    origin: Origin,
    /// Milliseconds since 1970, which is what the UI counts in.
    copied_at: u64,
}

#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Origin {
    name: String,
    flavour: Flavour,
    is_this_laptop: bool,
}

#[derive(Clone, PartialEq, Serialize)]
struct Keys {
    modifiers: [&'static str; 2],
    code: &'static str,
}

/// Ctrl+Alt+V, which a Mac calls Control+Option+V.
const KEYS: Keys = Keys {
    modifiers: ["ctrl", "alt"],
    code: "KeyV",
};

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum ShortcutProblem {
    /// Another app has it.
    InUse,
    /// It types a character on this keyboard.
    Types,
}

#[derive(Clone, PartialEq, Serialize)]
struct Update {
    status: &'static str,
}

#[derive(Clone, Default, PartialEq, Serialize)]
struct NoPairing {
    nearby: [(); 0],
    code: Option<()>,
    completed: Option<()>,
}

/// The whole text of a clip, for as long as the user holds Space.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipText {
    text: String,
    total_chars: usize,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PasteOutcome {
    Pasted,
    /// It is on the clipboard, and the user has to press the keys.
    Copied,
}

/// What the window is told, in order.
#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Event {
    State {
        state: View,
    },
    /// It is on screen now. `max_height` is what fits on this display.
    #[serde(rename_all = "camelCase")]
    Shown {
        max_height: f64,
    },
    /// It is on its way out.
    Closing,
    Hidden,
}

struct Entry {
    /// Stays with a text for as long as it is in the list, even when it is copied again.
    handle: u64,
    clip: Arc<Clip>,
    look: Look,
    copied_at: u64,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Hidden,
    Open,
    Closing,
}

pub struct Panel(Mutex<Shared>);

struct Shared {
    name: String,
    me: Option<EndpointId>,
    entries: Vec<Entry>,
    handles: u64,
    /// The clip that was removed last, and the handle it had.
    removed: Option<(ClipKey, u64)>,
    peers: Vec<PeerStatus>,
    flavours: Flavours,
    paused: bool,
    blocked: bool,
    too_large: bool,
    shortcut_problem: Option<ShortcutProblem>,
    events: Option<Channel<Event>>,
    sent: Option<View>,
    phase: Phase,
    /// Counts how often the panel was shown, so that a late timer can tell it is out of date.
    shows: u64,
    closed_at: Option<Time>,
    anchor: Anchor,
    display: Option<Display>,
    /// How tall the page says its content is.
    height: f64,
    /// The app to go back to.
    previous: Option<Target>,
}

fn epoch_ms(copied_at: Time) -> u64 {
    let moment = SystemTime::now().checked_sub(now().since(copied_at));
    let since_1970 = moment.and_then(|moment| moment.duration_since(UNIX_EPOCH).ok());
    since_1970.map_or(0, |age| u64::try_from(age.as_millis()).unwrap_or(u64::MAX))
}

fn text(clip: &Clip) -> &str {
    let Body::Text(text) = &clip.body;
    text
}

impl Shared {
    fn new(name: String) -> Self {
        Shared {
            name,
            me: None,
            entries: Vec::new(),
            handles: 0,
            removed: None,
            peers: Vec::new(),
            flavours: Flavours::default(),
            paused: false,
            blocked: false,
            too_large: false,
            shortcut_problem: None,
            events: None,
            sent: None,
            phase: Phase::Hidden,
            shows: 0,
            closed_at: None,
            anchor: Anchor::Centre,
            display: None,
            height: MAX_HEIGHT,
            previous: None,
        }
    }

    /// Takes over the list of recent clips. Returns whether one of them is new here and came
    /// from another laptop.
    fn set_history(&mut self, clips: Vec<Arc<Clip>>) -> bool {
        let mut old = mem::take(&mut self.entries);
        let mut has_arrived = false;
        for clip in clips {
            let key = clip.key();
            let entry = if let Some(index) = old.iter().position(|old| old.clip.key() == key) {
                old.swap_remove(index)
            } else {
                has_arrived |= Some(clip.origin.0) != self.me.map(|me| *me.as_bytes());
                let copied_at = epoch_ms(clip.copied_at);
                // The same text copied again is the same row, moved to the top.
                match old.iter().position(|old| old.clip.body == clip.body) {
                    Some(index) => Entry {
                        clip,
                        copied_at,
                        ..old.swap_remove(index)
                    },
                    None => Entry {
                        handle: self.handle_for(key),
                        look: Look::of(text(&clip)),
                        clip,
                        copied_at,
                    },
                }
            };
            self.entries.push(entry);
        }
        has_arrived
    }

    fn handle_for(&mut self, key: ClipKey) -> u64 {
        // A clip that comes back after "Undo" is the row it was.
        if let Some((_, handle)) = self.removed.take_if(|(removed, _)| *removed == key) {
            return handle;
        }
        self.handles += 1;
        self.handles
    }

    fn clip(&self, id: &str) -> Option<&Entry> {
        let handle: u64 = id.parse().ok()?;
        self.entries.iter().find(|entry| entry.handle == handle)
    }

    /// Ages are worked out against the time of day, which may have been changed.
    fn refresh_ages(&mut self) {
        for entry in &mut self.entries {
            entry.copied_at = epoch_ms(entry.clip.copied_at);
        }
    }

    fn view(&self) -> View {
        let mine = Origin {
            name: (if cfg!(target_os = "macos") {
                "This Mac"
            } else {
                "This laptop"
            })
            .into(),
            flavour: self.flavours.mine(),
            is_this_laptop: true,
        };
        let origin = |clip: &Clip| {
            let from = self
                .peers
                .iter()
                .find(|status| *status.peer.id.as_bytes() == clip.origin.0);
            from.map_or_else(
                || mine.clone(),
                |status| Origin {
                    name: status.peer.name.clone(),
                    flavour: self.flavours.of(status.peer.id),
                    is_this_laptop: false,
                },
            )
        };
        View {
            platform: system::PLATFORM,
            this_laptop: ThisLaptop {
                name: self.name.clone(),
                flavour: self.flavours.mine(),
            },
            laptops: self
                .peers
                .iter()
                .map(|PeerStatus { peer, reach }| Laptop {
                    id: peer.id.to_string(),
                    name: peer.name.clone(),
                    flavour: self.flavours.of(peer.id),
                    connection: match reach {
                        Reach::Direct | Reach::Relayed => "connected",
                        Reach::Connecting => "connecting",
                        Reach::Offline => "offline",
                    },
                })
                .collect(),
            clips: self
                .entries
                .iter()
                .map(|entry| Chip {
                    id: entry.handle.to_string(),
                    kind: match entry.look.kind {
                        Kind::Text => "text",
                        Kind::Link => "link",
                        Kind::Code => "code",
                        Kind::Colour => "colour",
                        Kind::Secret => "secret",
                    },
                    preview: entry.look.preview.clone(),
                    origin: origin(&entry.clip),
                    copied_at: entry.copied_at,
                })
                .collect(),
            paused: self.paused,
            clipboard_blocked: self.blocked,
            firewall_blocked: false,
            // With nothing paired there is nothing to sync with.
            show_too_large: self.too_large && !self.peers.is_empty() && !self.paused,
            shortcut: KEYS,
            shortcut_problem: self.shortcut_problem,
            update: Update { status: "idle" },
            pairing: NoPairing::default(),
        }
    }

    fn tell(&self, event: Event) {
        if let Some(events) = &self.events {
            // Fails only when the window is gone.
            let _ = events.send(event);
        }
    }

    fn tell_changes(&mut self) {
        let view = self.view();
        if self.sent.as_ref() != Some(&view) {
            self.tell(Event::State {
                state: view.clone(),
            });
            self.sent = Some(view);
        }
    }
}

impl Panel {
    pub fn new() -> Self {
        Panel(Mutex::new(Shared::new(system::laptop_name())))
    }

    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes what the panel knows, and tells the window if that changes what it shows.
    /// Nothing in `edit` may wait for the main thread or call into the window.
    fn edit<T>(&self, edit: impl FnOnce(&mut Shared) -> T) -> T {
        let mut shared = self.lock();
        let result = edit(&mut shared);
        shared.tell_changes();
        result
    }
}

pub fn update(app: &AppHandle, status: &Status) {
    let panel = app.state::<Panel>();
    match status {
        Status::History(clips) => {
            let (has_arrived, is_hidden) = panel.edit(|shared| {
                let has_arrived = shared.set_history(clips.clone());
                (has_arrived, shared.phase == Phase::Hidden)
            });
            if has_arrived && is_hidden {
                tray::pulse(app);
            }
        }
        Status::Peers(peers) => {
            // Outside the lock, because this takes another one.
            let flavours = flavours::get(app);
            panel.edit(|shared| {
                shared.peers.clone_from(peers);
                shared.flavours = flavours;
            });
        }
        Status::ClipboardBlocked(blocked) => panel.edit(|shared| shared.blocked = *blocked),
        Status::Copied { too_large, .. } => panel.edit(|shared| shared.too_large = *too_large),
        Status::Received | Status::Chosen => panel.edit(|shared| shared.too_large = false),
        Status::Nearby(_) | Status::Paired(_) | Status::CodeLocked => {}
    }
}

pub fn show_rules(app: &AppHandle, rules: &Rules) {
    app.state::<Panel>()
        .edit(|shared| shared.paused = rules.paused);
}

/// Call once sync has started.
pub fn ready(app: &AppHandle, me: EndpointId) {
    app.state::<Panel>().edit(|shared| shared.me = Some(me));
    let problem = register_shortcut(app);
    if let Some(problem) = problem {
        tracing::warn!(?problem, "the shortcut is not available");
    }
    app.state::<Panel>()
        .edit(|shared| shared.shortcut_problem = problem);
}

fn register_shortcut(app: &AppHandle) -> Option<ShortcutProblem> {
    if paste::shortcut_types_a_character() {
        return Some(ShortcutProblem::Types);
    }
    let keys = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyV);
    let registered = app.global_shortcut().on_shortcut(keys, |app, _, event| {
        if event.state == ShortcutState::Pressed {
            toggle(app, Anchor::Centre);
        }
    });
    // The system does not say more than that it refused.
    registered.err().map(|_| ShortcutProblem::InUse)
}

/// Makes the window, hidden, so that it can open at once later.
pub fn create(app: &AppHandle) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("index.html".into()))
        .title("Chippy")
        .inner_size(WIDTH, MAX_HEIGHT)
        .decorations(false)
        .shadow(true)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .focused(false)
        // Otherwise F5 would reload the page and Ctrl+P would print it.
        .browser_accelerator_keys(false)
        .build()?;
    Ok(())
}

/// Opens the panel, or closes it if it is open.
pub fn toggle(app: &AppHandle, anchor: Anchor) {
    let panel = app.state::<Panel>();
    let (phase, closed_at) = {
        let shared = panel.lock();
        (shared.phase, shared.closed_at)
    };
    let is_same_click = matches!(anchor, Anchor::Icon(_))
        && closed_at.is_some_and(|closed_at| now().since(closed_at) < SAME_CLICK);
    match phase {
        Phase::Open => hide(app, true),
        Phase::Closing | Phase::Hidden if is_same_click => {}
        Phase::Closing | Phase::Hidden => show(app, anchor),
    }
}

pub fn show(app: &AppHandle, anchor: Anchor) {
    let handle = app.clone();
    // Straight away if this is the main thread, which is where the shortcut and the icon
    // report from.
    if let Err(error) = app.run_on_main_thread(move || show_now(&handle, anchor)) {
        tracing::error!(%error, "could not show the panel");
    }
}

fn show_now(app: &AppHandle, anchor: Anchor) {
    let Some(window) = app.get_webview_window(WINDOW) else {
        return;
    };
    let started = Instant::now();
    let previous = paste::target();
    let display = display_for(&window, anchor, previous);
    let rect = app.state::<Panel>().edit(|shared| {
        shared.shows += 1;
        // While it is open, the app to go back to is the one from before it opened.
        if shared.phase == Phase::Hidden {
            shared.previous = previous;
        }
        shared.phase = Phase::Open;
        shared.anchor = anchor;
        shared.display = display;
        shared.refresh_ages();
        let max_height = display.map_or(MAX_HEIGHT, Display::max_height);
        shared.tell(Event::Shown { max_height });
        display.map(|display| display.place(anchor, shared.height))
    });
    system::rest(&window, false);
    let result = (|| {
        if let Some(rect) = rect {
            move_to(&window, rect)?;
        }
        window.show()?;
        window.set_focus()
    })();
    match result {
        Ok(()) => tracing::info!(took = ?started.elapsed(), "showed the panel"),
        Err(error) => tracing::error!(%error, "could not show the panel"),
    }
}

/// The display to open on: the one with the icon, or the one with the app in use.
fn display_for(
    window: &WebviewWindow,
    anchor: Anchor,
    previous: Option<Target>,
) -> Option<Display> {
    let point = match anchor {
        Anchor::Icon(icon) => Some((icon.x + icon.width / 2.0, icon.y + icon.height / 2.0)),
        Anchor::Centre => previous.and_then(Target::centre),
    };
    let monitor = point
        .and_then(|(x, y)| window.monitor_from_point(x, y).ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten())
        .or_else(|| window.current_monitor().ok().flatten())?;
    let work = monitor.work_area();
    Some(Display {
        work: Rect {
            x: f64::from(work.position.x),
            y: f64::from(work.position.y),
            width: f64::from(work.size.width),
            height: f64::from(work.size.height),
        },
        scale: monitor.scale_factor(),
    })
}

/// Puts what can be seen of the window at `rect`.
fn move_to(window: &WebviewWindow, rect: Rect) -> tauri::Result<()> {
    // A display with another scale makes the system resize the window as it arrives there,
    // so everything is set again once it has.
    for _ in 0..2 {
        // On Windows the window has an edge around it that cannot be seen.
        let (outer, inner) = (window.outer_position()?, window.inner_position()?);
        let edge = (f64::from(inner.x - outer.x), f64::from(inner.y - outer.y));
        window.set_position(PhysicalPosition::new(rect.x - edge.0, rect.y - edge.1))?;
        window.set_size(PhysicalSize::new(rect.width, rect.height))?;
    }
    Ok(())
}

/// Closes the panel. With `go_back` the app that was in use gets the keyboard again.
pub fn hide(app: &AppHandle, go_back: bool) {
    let closing = app.state::<Panel>().edit(|shared| {
        if shared.phase != Phase::Open {
            return None;
        }
        shared.phase = Phase::Closing;
        shared.closed_at = Some(now());
        shared.tell(Event::Closing);
        Some((shared.shows, shared.previous))
    });
    let Some((shows, previous)) = closing else {
        return;
    };
    if go_back && let Some(previous) = previous {
        previous.activate();
    }
    let app = app.clone();
    async_runtime::spawn(async move {
        sleep(CLOSE).await;
        let handle = app.clone();
        // On the main thread, so that it cannot cross with the panel being shown again.
        let _ = app.run_on_main_thread(move || hide_now(&handle, shows));
    });
}

fn hide_now(app: &AppHandle, shows: u64) {
    let is_current = app.state::<Panel>().edit(|shared| {
        let is_current = shared.phase == Phase::Closing && shared.shows == shows;
        if is_current {
            shared.phase = Phase::Hidden;
            shared.previous = None;
            shared.tell(Event::Hidden);
        }
        is_current
    });
    if is_current && let Some(window) = app.get_webview_window(WINDOW) {
        if let Err(error) = window.hide() {
            tracing::error!(%error, "could not hide the panel");
        }
        system::rest(&window, true);
    }
}

/// The panel lost the keyboard, which is how a click outside it shows.
pub fn lost_focus(app: &AppHandle) {
    hide(app, false);
}

#[tauri::command]
pub fn watch_panel(panel: State<'_, Panel>, window: WebviewWindow, events: Channel<Event>) -> View {
    let (view, is_hidden) = {
        let mut shared = panel.lock();
        let view = shared.view();
        shared.sent = Some(view.clone());
        shared.events = Some(events);
        // The page may load after the panel was first asked for.
        if shared.phase == Phase::Open {
            let max_height = shared.display.map_or(MAX_HEIGHT, Display::max_height);
            shared.tell(Event::Shown { max_height });
        }
        (view, shared.phase == Phase::Hidden)
    };
    // The page is ready now, and usually waits a long time before it is first looked at.
    if is_hidden {
        system::rest(&window, true);
    }
    view
}

/// The page says how tall its content is, in the UI's pixels.
#[tauri::command]
pub fn set_panel_height(app: AppHandle, window: WebviewWindow, height: f64) {
    if !height.is_finite() {
        return;
    }
    let rect = app.state::<Panel>().edit(|shared| {
        let height = height.clamp(1.0, MAX_HEIGHT);
        let has_changed = (shared.height - height).abs() >= 0.5;
        shared.height = height;
        let display = shared.display.filter(|_| has_changed)?;
        (shared.phase != Phase::Hidden).then(|| display.place(shared.anchor, height))
    });
    if let Some(rect) = rect
        && let Err(error) = move_to(&window, rect)
    {
        tracing::warn!(%error, "could not resize the panel");
    }
}

#[tauri::command]
pub fn hide_panel(app: AppHandle) {
    hide(&app, true);
}

#[tauri::command]
pub fn read_clip(panel: State<'_, Panel>, id: String, max_chars: usize) -> ClipText {
    let shared = panel.lock();
    let text = shared.clip(&id).map_or("", |entry| text(&entry.clip));
    ClipText {
        text: text.chars().take(max_chars.min(MOST_CHARS)).collect(),
        total_chars: text.chars().count(),
    }
}

/// Puts the clip on the clipboard, which also makes it the newest one on every laptop.
fn choose(app: &AppHandle, id: &str) -> bool {
    let clip = app
        .state::<Panel>()
        .lock()
        .clip(id)
        .map(|entry| entry.clip.clone());
    let (Some(clip), Some(sync)) = (clip, app.try_state::<Sync>()) else {
        return false;
    };
    match sync.choose(&clip) {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(%error, "could not copy a clip");
            false
        }
    }
}

/// Fails without saying why, because the UI can only suggest trying again.
#[tauri::command]
pub async fn copy_clip(app: AppHandle, id: String) -> Result<(), ()> {
    let copied = async_runtime::spawn_blocking(move || choose(&app, &id)).await;
    if copied.unwrap_or(false) {
        Ok(())
    } else {
        Err(())
    }
}

#[tauri::command]
pub async fn paste_clip(app: AppHandle, id: String) -> Result<PasteOutcome, ()> {
    let pasted = async_runtime::spawn_blocking(move || {
        if !choose(&app, &id) {
            return None;
        }
        let previous = app.state::<Panel>().lock().previous;
        // Bringing the other app to the front closes the panel, as any click outside would.
        Some(previous.is_some_and(Target::paste))
    });
    match pasted.await {
        Ok(Some(true)) => Ok(PasteOutcome::Pasted),
        Ok(Some(false)) => Ok(PasteOutcome::Copied),
        Ok(None) | Err(_) => Err(()),
    }
}

#[tauri::command]
pub fn remove_clip(app: AppHandle, panel: State<'_, Panel>, id: String) {
    let key = {
        let mut shared = panel.lock();
        let Some(entry) = shared.clip(&id) else {
            return;
        };
        let removed = (entry.clip.key(), entry.handle);
        shared.removed = Some(removed);
        removed.0
    };
    if let Some(sync) = app.try_state::<Sync>() {
        sync.remove_clip(key);
    }
}

#[tauri::command]
pub fn undo_remove(app: AppHandle) {
    if let Some(sync) = app.try_state::<Sync>() {
        sync.undo_remove();
    }
}

#[tauri::command]
pub fn set_paused(app: AppHandle, paused: bool) {
    privacy::change(&app, move |rules| rules.paused = paused);
}

#[tauri::command]
pub fn dismiss_too_large(panel: State<'_, Panel>) {
    panel.edit(|shared| shared.too_large = false);
}

#[tauri::command]
pub fn add_laptop(app: AppHandle) {
    pairing::open(&app);
}

#[tauri::command]
pub fn quit_chippy(app: AppHandle) {
    quit(&app);
}

#[cfg(test)]
mod tests {
    use chippy_core::{ClipId, LaptopId};
    use chippy_net::{Peer, SecretKey};

    use super::*;

    fn clip(origin: EndpointId, number: u64, text: &str) -> Arc<Clip> {
        Arc::new(Clip {
            id: ClipId { session: 7, number },
            origin: LaptopId(*origin.as_bytes()),
            copied_at: now(),
            order: number,
            body: Body::Text(text.into()),
        })
    }

    fn paired() -> (Shared, EndpointId, EndpointId) {
        let mut ids = [(); 2].map(|()| SecretKey::generate().public());
        ids.sort();
        let [me, other] = ids;
        let mut shared = Shared::new("ThinkPad".into());
        shared.me = Some(me);
        shared.peers = vec![PeerStatus {
            peer: Peer {
                id: other,
                name: "MacBook".into(),
            },
            reach: Reach::Direct,
        }];
        (shared, me, other)
    }

    /// The UI relies on these exact names.
    #[test]
    fn the_window_gets_the_shape_it_expects() {
        let (mut shared, me, other) = paired();
        shared.shortcut_problem = Some(ShortcutProblem::InUse);
        let has_arrived = shared.set_history(vec![
            clip(other, 2, "https://example.net/a  b"),
            clip(me, 1, "ghp_0123456789abcdefghij"),
        ]);
        assert!(has_arrived);
        let view = serde_json::to_value(shared.view()).unwrap();
        let copied_at = |index: usize| view["clips"][index]["copiedAt"].clone();
        assert!(copied_at(0).as_u64().unwrap() > 1_700_000_000_000);
        let this_laptop = if cfg!(target_os = "macos") {
            "This Mac"
        } else {
            "This laptop"
        };
        let expected = serde_json::json!({
            "platform": system::PLATFORM,
            "thisLaptop": { "name": "ThinkPad", "flavour": "sea-salt" },
            "laptops": [{
                "id": other.to_string(),
                "name": "MacBook",
                "flavour": "paprika",
                "connection": "connected",
            }],
            "clips": [
                {
                    "id": "1",
                    "kind": "text",
                    "preview": "https://example.net/a b",
                    "origin": { "name": "MacBook", "flavour": "paprika", "isThisLaptop": false },
                    "copiedAt": copied_at(0),
                },
                {
                    "id": "2",
                    "kind": "secret",
                    "preview": null,
                    "origin": { "name": this_laptop, "flavour": "sea-salt", "isThisLaptop": true },
                    "copiedAt": copied_at(1),
                },
            ],
            "paused": false,
            "clipboardBlocked": false,
            "firewallBlocked": false,
            "showTooLarge": false,
            "shortcut": { "modifiers": ["ctrl", "alt"], "code": "KeyV" },
            "shortcutProblem": "in-use",
            "update": { "status": "idle" },
            "pairing": { "nearby": [], "code": null, "completed": null },
        });
        assert_eq!(view, expected);

        let events = [
            Event::Shown { max_height: 460.0 },
            Event::Closing,
            Event::Hidden,
        ];
        assert_eq!(
            serde_json::to_value(events).unwrap(),
            serde_json::json!([
                { "type": "shown", "maxHeight": 460.0 },
                { "type": "closing" },
                { "type": "hidden" },
            ])
        );
        let outcomes = [PasteOutcome::Pasted, PasteOutcome::Copied];
        let outcomes = serde_json::to_value(outcomes).unwrap();
        assert_eq!(outcomes, serde_json::json!(["pasted", "copied"]));
    }

    #[test]
    fn a_row_stays_the_same_row_when_its_text_is_copied_again() {
        let (mut shared, me, other) = paired();
        let ids = |shared: &Shared| -> Vec<String> {
            let view = shared.view();
            view.clips.into_iter().map(|chip| chip.id).collect()
        };
        assert!(!shared.set_history(vec![clip(me, 2, "two"), clip(me, 1, "one")]));
        assert_eq!(ids(&shared), ["1", "2"]);

        // Copied again on the other laptop: it moves up and changes colour, as the same row.
        assert!(shared.set_history(vec![clip(other, 9, "one"), clip(me, 2, "two")]));
        assert_eq!(ids(&shared), ["2", "1"]);
        assert!(!shared.view().clips[0].origin.is_this_laptop);
        assert!(!shared.set_history(vec![clip(other, 9, "one"), clip(me, 2, "two")]));

        // Removed, and brought back with "Undo".
        let removed = shared
            .clip("1")
            .map(|entry| (entry.clip.key(), entry.handle));
        shared.removed = removed;
        shared.set_history(vec![clip(other, 9, "one")]);
        assert_eq!(ids(&shared), ["2"]);
        assert!(shared.clip("1").is_none(), "its text is no longer here");
        shared.set_history(vec![clip(other, 9, "one"), clip(me, 2, "two")]);
        assert_eq!(ids(&shared), ["2", "1"]);

        // Anything else is a new row.
        shared.set_history(vec![clip(me, 3, "three"), clip(other, 9, "one")]);
        assert_eq!(ids(&shared), ["3", "2"]);
    }

    #[test]
    fn the_too_large_message_needs_someone_to_sync_with() {
        let (mut shared, ..) = paired();
        shared.too_large = true;
        assert!(shared.view().show_too_large);
        shared.paused = true;
        assert!(!shared.view().show_too_large);
        shared.paused = false;
        shared.peers.clear();
        assert!(!shared.view().show_too_large);
    }
}

//! The window for adding a laptop, and the commands it may call.

use std::{
    sync::{Mutex, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use chippy_net::{CODE_LIFETIME, EndpointId, PairError, Peer, PeerStatus};
use chippy_sync::{Error, Status, Sync};
use serde::Serialize;
use tauri::{
    AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, async_runtime,
    ipc::Channel, webview::PageLoadEvent,
};

use crate::{
    flavours::{self, Flavour, Flavours},
    shortcut::Keys,
    system,
};

/// Also named in `capabilities/pairing.json`, which lists what the window may do.
pub const WINDOW: &str = "pairing";

/// What the window shows. The same as `PairingState` in `src/core/types.ts`.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    platform: &'static str,
    this_laptop: Named,
    laptops: Vec<Laptop>,
    pairing: Progress,
    /// The keys that open the panel, unless they do not work.
    opens_with: Option<Keys>,
    starts_at_login: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Named {
    name: String,
    flavour: Flavour,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct Laptop {
    id: String,
    name: String,
    flavour: Flavour,
}

/// A laptop that is not paired, and so has no flavour.
#[derive(Clone, Debug, PartialEq, Serialize)]
struct Nearby {
    id: String,
    name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
struct Progress {
    nearby: Vec<Nearby>,
    code: Option<Shown>,
    completed: Option<String>,
}

#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Shown {
    text: String,
    /// Milliseconds since 1970, which is what the UI counts in.
    expires_at: u64,
    locked: bool,
}

/// Never prints the code.
impl std::fmt::Debug for Shown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Shown(hidden)")
    }
}

impl From<&Peer> for Nearby {
    fn from(peer: &Peer) -> Self {
        Nearby {
            id: peer.id.to_string(),
            name: peer.name.clone(),
        }
    }
}

impl View {
    fn new(name: String) -> Self {
        View {
            platform: system::PLATFORM,
            this_laptop: Named {
                name,
                flavour: Flavours::default().mine(),
            },
            laptops: Vec::new(),
            pairing: Progress::default(),
            opens_with: None,
            starts_at_login: false,
        }
    }

    fn apply(&mut self, status: &Status, flavours: &Flavours) {
        match status {
            Status::Peers(peers) => {
                self.this_laptop.flavour = flavours.mine();
                self.laptops = peers
                    .iter()
                    .map(|PeerStatus { peer, .. }| Laptop {
                        id: peer.id.to_string(),
                        name: peer.name.clone(),
                        flavour: flavours.of(peer.id),
                    })
                    .collect();
            }
            Status::Nearby(peers) => self.pairing.nearby = peers.iter().map(Nearby::from).collect(),
            Status::Paired(peer) => {
                self.pairing.code = None;
                self.pairing.completed = Some(peer.id.to_string());
            }
            Status::CodeLocked => {
                if let Some(code) = &mut self.pairing.code {
                    code.locked = true;
                }
            }
            Status::History(_)
            | Status::Copied { .. }
            | Status::Received
            | Status::Chosen
            | Status::ClipboardBlocked(_) => {}
        }
    }
}

pub struct Pairing(Mutex<Shared>);

struct Shared {
    view: View,
    /// Present while the window is open.
    changes: Option<Channel<View>>,
}

impl Pairing {
    pub fn new(name: String) -> Self {
        Pairing(Mutex::new(Shared {
            view: View::new(name),
            changes: None,
        }))
    }

    fn edit<T>(&self, edit: impl FnOnce(&mut Shared) -> T) -> T {
        let mut shared = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let before = shared.view.clone();
        let result = edit(&mut shared);
        if shared.view != before
            && let Some(changes) = &shared.changes
        {
            // Fails only when the window is closing.
            let _ = changes.send(shared.view.clone());
        }
        result
    }
}

/// Opens the window with a new code, or brings it forward if it is already open.
pub fn open(app: &AppHandle) {
    if app.get_webview_window(WINDOW).is_none() {
        show_code(app);
    }
    show_window(app, true);
}

pub fn update(app: &AppHandle, status: &Status) {
    // Outside the lock, because this takes another one.
    let flavours = flavours::get(app);
    app.state::<Pairing>()
        .edit(|shared| shared.view.apply(status, &flavours));
    // A laptop may use an invitation after the window was closed. Whoever sits here has to be
    // told, because the other laptop now gets everything they copy.
    if matches!(status, Status::Paired(_)) {
        show_window(app, false);
    }
}

/// This laptop got another name.
pub fn set_name(app: &AppHandle, name: &str) {
    app.state::<Pairing>()
        .edit(|shared| name.clone_into(&mut shared.view.this_laptop.name));
}

pub fn show_shortcut(app: &AppHandle, keys: Option<Keys>) {
    app.state::<Pairing>()
        .edit(|shared| shared.view.opens_with = keys);
}

pub fn show_start(app: &AppHandle, starts_at_login: bool) {
    app.state::<Pairing>()
        .edit(|shared| shared.view.starts_at_login = starts_at_login);
}

/// The code stops working as soon as nobody can see it.
pub fn closed(app: &AppHandle) {
    app.state::<Pairing>().edit(|shared| {
        shared.changes = None;
        shared.view.pairing.code = None;
        shared.view.pairing.completed = None;
    });
    if let Some(sync) = app.try_state::<Sync>() {
        sync.hide_code();
    }
}

fn show_code(app: &AppHandle) {
    let Some(sync) = app.try_state::<Sync>() else {
        return;
    };
    let text = sync.show_code().to_string();
    let expires = SystemTime::now() + CODE_LIFETIME;
    let expires = expires.duration_since(UNIX_EPOCH).unwrap_or_default();
    app.state::<Pairing>().edit(|shared| {
        shared.view.pairing.completed = None;
        shared.view.pairing.code = Some(Shown {
            text,
            expires_at: u64::try_from(expires.as_millis()).unwrap_or(u64::MAX),
            locked: false,
        });
    });
}

fn show_window(app: &AppHandle, focus: bool) {
    let app = app.clone();
    // Making a window from an event handler would block the thread that has to make it.
    async_runtime::spawn(async move {
        let result = match app.get_webview_window(WINDOW) {
            Some(window) => bring_forward(&window, focus),
            None => build_window(&app, focus),
        };
        if let Err(error) = result {
            tracing::error!(%error, "could not show the pairing window");
        }
    });
}

fn bring_forward(window: &WebviewWindow, focus: bool) -> tauri::Result<()> {
    window.unminimize()?;
    window.show()?;
    if focus {
        window.set_focus()?;
    }
    Ok(())
}

fn build_window(app: &AppHandle, focus: bool) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("pairing.html".into()))
        .title("Add a laptop")
        .inner_size(360.0, 340.0)
        .resizable(false)
        .maximizable(false)
        .center()
        .focused(focus)
        // Shown once there is something in it.
        .visible(false)
        .on_page_load(move |window, page| {
            if page.event() == PageLoadEvent::Finished
                && let Err(error) = bring_forward(&window, focus)
            {
                tracing::error!(%error, "could not show the pairing window");
            }
        })
        .build()?;
    Ok(())
}

#[tauri::command]
pub fn watch_pairing(pairing: State<'_, Pairing>, changes: Channel<View>) -> View {
    pairing.edit(|shared| {
        shared.changes = Some(changes);
        shared.view.clone()
    })
}

#[tauri::command]
pub fn start_pairing(app: AppHandle) {
    show_code(&app);
}

#[tauri::command]
pub fn close_pairing(window: WebviewWindow) {
    if let Err(error) = window.close() {
        tracing::error!(%error, "could not close the pairing window");
    }
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum JoinResult {
    Paired,
    WrongCode,
    Locked,
    Expired,
    Unreachable,
}

impl From<Result<Peer, PairError>> for JoinResult {
    fn from(result: Result<Peer, PairError>) -> Self {
        match result {
            Ok(_) => JoinResult::Paired,
            Err(PairError::WrongCode) => JoinResult::WrongCode,
            Err(PairError::Locked) => JoinResult::Locked,
            Err(PairError::Refused) => JoinResult::Expired,
            Err(
                PairError::Unreachable
                | PairError::Stopped
                | PairError::NotATicket
                | PairError::OwnTicket,
            ) => JoinResult::Unreachable,
        }
    }
}

#[tauri::command]
pub async fn join_nearby(app: AppHandle, laptop_id: String, code: String) -> JoinResult {
    let Some(sync) = app.try_state::<Sync>().map(|sync| sync.inner().clone()) else {
        return JoinResult::Unreachable;
    };
    let result = match (laptop_id.parse::<EndpointId>(), code.parse()) {
        (Ok(id), Ok(code)) => sync.join_with_code(id, &code).await,
        (Ok(_), Err(error)) => Err(error),
        (Err(_), _) => Err(PairError::Unreachable),
    };
    if let Err(error) = &result {
        tracing::info!(%error, "not paired");
    }
    result.into()
}

/// Fails without saying why, because the UI can only suggest trying again.
#[tauri::command]
pub async fn copy_invitation(app: AppHandle) -> Result<(), ()> {
    let sync = app.try_state::<Sync>().map(|sync| sync.inner().clone());
    match sync.ok_or(())?.copy_ticket().await {
        Ok(()) => Ok(()),
        Err(error) => {
            tracing::warn!(%error, "could not copy an invitation");
            Err(())
        }
    }
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum InvitationResult {
    Paired,
    Invalid,
    Unreachable,
}

impl From<Result<Peer, Error>> for InvitationResult {
    fn from(result: Result<Peer, Error>) -> Self {
        match result {
            Ok(_) => InvitationResult::Paired,
            Err(Error::Pair(PairError::Unreachable | PairError::Stopped)) => {
                InvitationResult::Unreachable
            }
            Err(_) => InvitationResult::Invalid,
        }
    }
}

#[tauri::command]
pub async fn accept_invitation(app: AppHandle, invitation: String) -> InvitationResult {
    let Some(sync) = app.try_state::<Sync>().map(|sync| sync.inner().clone()) else {
        return InvitationResult::Unreachable;
    };
    let result = sync.join_with_ticket(&invitation).await;
    if let Err(error) = &result {
        tracing::info!(%error, "not paired");
    }
    result.into()
}

#[cfg(test)]
mod tests {
    use chippy_net::{Reach, SecretKey};

    use super::*;

    fn peer(name: &str) -> Peer {
        Peer {
            id: SecretKey::generate().public(),
            name: name.into(),
        }
    }

    /// The UI relies on these exact names.
    #[test]
    fn the_window_gets_the_shape_it_expects() {
        let mut view = View::new("ThinkPad".into());
        let other = peer("MacBook");
        view.pairing.code = Some(Shown {
            text: "K7M4QXP".into(),
            expires_at: 5,
            locked: false,
        });
        let flavours = Flavours::default();
        view.apply(&Status::Nearby(vec![other.clone()]), &flavours);
        view.apply(&Status::CodeLocked, &flavours);
        let laptop = serde_json::json!({ "id": other.id.to_string(), "name": "MacBook" });
        let expected = serde_json::json!({
            "platform": system::PLATFORM,
            "thisLaptop": { "name": "ThinkPad", "flavour": "sea-salt" },
            "laptops": [],
            "pairing": {
                "nearby": [laptop],
                "code": { "text": "K7M4QXP", "expiresAt": 5, "locked": true },
                "completed": null,
            },
            "opensWith": null,
            "startsAtLogin": false,
        });
        assert_eq!(serde_json::to_value(&view).unwrap(), expected);
        assert!(!format!("{view:?}").contains("K7M4QXP"));

        view.apply(&Status::Paired(other.clone()), &flavours);
        let reach = Reach::Direct;
        let peer = other.clone();
        view.apply(&Status::Peers(vec![PeerStatus { peer, reach }]), &flavours);
        view.opens_with = Some(Keys::default());
        view.starts_at_login = true;
        let mut view = serde_json::to_value(&view).unwrap();
        // What differs from run to run, or from one system to the other, is made the same.
        assert_eq!(view["laptops"][0]["id"], other.id.to_string());
        assert_eq!(view["pairing"]["completed"], other.id.to_string());
        view["laptops"][0]["id"] = "abc".into();
        view["pairing"]["nearby"][0]["id"] = "abc".into();
        view["pairing"]["completed"] = "abc".into();
        view["platform"] = "windows".into();
        // The UI's own tests draw the window from the same file.
        let expected: serde_json::Value =
            serde_json::from_str(include_str!("../shapes/pairing.json")).unwrap();
        assert_eq!(view, expected);
    }

    #[test]
    fn results_use_the_words_the_ui_knows() {
        let words = |result: Result<Peer, PairError>| {
            serde_json::to_value(JoinResult::from(result)).unwrap()
        };
        assert_eq!(words(Ok(peer("MacBook"))), "paired");
        assert_eq!(words(Err(PairError::WrongCode)), "wrong-code");
        assert_eq!(words(Err(PairError::Locked)), "locked");
        assert_eq!(words(Err(PairError::Refused)), "expired");
        assert_eq!(words(Err(PairError::Unreachable)), "unreachable");
        let words =
            |error| serde_json::to_value(InvitationResult::from(Err(Error::Pair(error)))).unwrap();
        assert_eq!(words(PairError::Refused), "invalid");
        assert_eq!(words(PairError::OwnTicket), "invalid");
        assert_eq!(words(PairError::Unreachable), "unreachable");
    }
}

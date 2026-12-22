//! The settings window, and the commands it may call.

use std::sync::{Mutex, PoisonError};

use chippy_net::{EndpointId, PeerStatus, Reach};
use chippy_sync::{App, Sync};
use serde::Serialize;
use tauri::{
    AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, async_runtime,
    ipc::Channel, webview::PageLoadEvent,
};

use crate::{
    flavours::{self, Flavour},
    panel,
    prefs::{self, ThemeChoice},
    shortcut::{self, Answer, Keys, Problem},
    system,
};

/// Also named in `capabilities/settings.json`, which lists what the window may do.
pub const WINDOW: &str = "settings";

/// What the window shows. The same as `SettingsState` in `src/core/types.ts`.
#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    platform: &'static str,
    version: &'static str,
    this_laptop: ThisLaptop,
    laptops: Vec<Laptop>,
    shortcut: Keys,
    shortcut_problem: Option<Problem>,
    /// Whether there is anything for "Clear" to clear. The clips themselves stay out of here.
    has_clips: bool,
    /// Chippy cannot update itself yet.
    update: Update,
    settings: Choices,
}

#[derive(Clone, PartialEq, Serialize)]
struct Update {
    status: &'static str,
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

#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Choices {
    start_at_login: bool,
    theme: ThemeChoice,
    /// Added by the user.
    excluded_apps: Vec<Named>,
    /// Names of the password managers that are ignored from the start.
    password_managers: Vec<String>,
    /// Password managers that the user wants recorded after all.
    recorded_apps: Vec<Named>,
}

/// An app, for showing in a list.
#[derive(Clone, PartialEq, Serialize)]
pub struct Named {
    id: String,
    name: String,
}

impl From<&App> for Named {
    fn from(app: &App) -> Self {
        Named {
            id: app.id().to_owned(),
            name: app.name().to_owned(),
        }
    }
}

#[derive(Default)]
pub struct Settings(Mutex<Shown>);

#[derive(Default)]
struct Shown {
    /// Present while the window is open.
    changes: Option<Channel<View>>,
    sent: Option<View>,
}

/// Everything is looked up when it is asked for, one thing after the other, so that no two
/// locks are ever held together.
fn view(app: &AppHandle) -> View {
    let prefs = prefs::get(app);
    let flavours = flavours::get(app);
    let (shortcut, shortcut_problem) = shortcut::current(app);
    let (ignored, recorded) = prefs.rules.password_managers(cfg!(windows));
    let mut password_managers: Vec<String> =
        ignored.iter().map(|app| app.name().to_owned()).collect();
    password_managers.dedup();
    View {
        platform: system::PLATFORM,
        version: env!("CARGO_PKG_VERSION"),
        this_laptop: ThisLaptop {
            name: prefs.laptop_name(),
            flavour: flavours.mine(),
        },
        laptops: crate::laptops::shown(app)
            .into_iter()
            .map(|PeerStatus { peer, reach }| Laptop {
                id: peer.id.to_string(),
                flavour: flavours.of(peer.id),
                name: peer.name,
                connection: match reach {
                    Reach::Direct | Reach::Relayed => "connected",
                    Reach::Connecting => "connecting",
                    Reach::Offline => "offline",
                },
            })
            .collect(),
        shortcut,
        shortcut_problem,
        has_clips: panel::has_clips(app),
        update: Update { status: "idle" },
        settings: Choices {
            start_at_login: system::starts_at_login(app),
            theme: prefs.theme,
            excluded_apps: prefs.rules.added().iter().map(Named::from).collect(),
            password_managers,
            recorded_apps: recorded.iter().map(Named::from).collect(),
        },
    }
}

/// Something that the window shows may have changed. Does nothing while it is closed.
pub fn refresh(app: &AppHandle) {
    let Some(settings) = app.try_state::<Settings>() else {
        return;
    };
    let is_open = |settings: &Settings| {
        let shown = settings.0.lock().unwrap_or_else(PoisonError::into_inner);
        shown.changes.is_some()
    };
    if !is_open(&settings) {
        return;
    }
    let view = view(app);
    let mut shown = settings.0.lock().unwrap_or_else(PoisonError::into_inner);
    if shown.sent.as_ref() != Some(&view)
        && let Some(changes) = &shown.changes
    {
        // Fails only when the window is closing.
        let _ = changes.send(view.clone());
        shown.sent = Some(view);
    }
}

/// Opens the window, or brings it forward if it is already open.
pub fn open(app: &AppHandle) {
    let app = app.clone();
    // Making a window from an event handler would block the thread that has to make it.
    async_runtime::spawn(async move {
        let result = match app.get_webview_window(WINDOW) {
            Some(window) => bring_forward(&window),
            None => build_window(&app),
        };
        if let Err(error) = result {
            tracing::error!(%error, "could not show the settings");
        }
    });
}

pub fn closed(app: &AppHandle) {
    let settings = app.state::<Settings>();
    *settings.0.lock().unwrap_or_else(PoisonError::into_inner) = Shown::default();
}

fn bring_forward(window: &WebviewWindow) -> tauri::Result<()> {
    window.unminimize()?;
    window.show()?;
    window.set_focus()
}

fn build_window(app: &AppHandle) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, WINDOW, WebviewUrl::App("settings.html".into()))
        .title("Chippy settings")
        .inner_size(600.0, 640.0)
        .min_inner_size(480.0, 320.0)
        .maximizable(false)
        .center()
        // Shown once there is something in it.
        .visible(false)
        .browser_accelerator_keys(false)
        .on_page_load(|window, page| {
            if page.event() == PageLoadEvent::Finished
                && let Err(error) = bring_forward(&window)
            {
                tracing::error!(%error, "could not show the settings");
            }
        })
        .build()?;
    Ok(())
}

#[tauri::command]
pub fn watch_settings(
    app: AppHandle,
    settings: State<'_, Settings>,
    changes: Channel<View>,
) -> View {
    let view = view(&app);
    let mut shown = settings.0.lock().unwrap_or_else(PoisonError::into_inner);
    shown.changes = Some(changes);
    shown.sent = Some(view.clone());
    view
}

#[tauri::command]
pub fn close_settings(window: WebviewWindow) {
    if let Err(error) = window.close() {
        tracing::error!(%error, "could not close the settings");
    }
}

/// With no ID, what this laptop is called everywhere. With one, what that laptop is called
/// here. An empty name goes back to the laptop's own.
#[tauri::command]
pub fn rename_laptop(app: AppHandle, id: Option<String>, name: String) {
    let name = Some(chippy_sync::clean_name(&name)).filter(|name| !name.is_empty());
    prefs::change(&app, move |prefs| match (id, name) {
        (None, name) => prefs.name = name.filter(|name| *name != system::laptop_name()),
        (Some(id), Some(name)) if id.parse::<EndpointId>().is_ok() => {
            prefs.nicknames.insert(id, name);
        }
        (Some(id), _) => {
            prefs.nicknames.remove(&id);
        }
    });
}

#[tauri::command]
pub fn set_flavour(app: AppHandle, id: Option<String>, flavour: Flavour) {
    let id = match id.map(|id| id.parse::<EndpointId>()) {
        None => None,
        Some(Ok(id)) => Some(id),
        Some(Err(_)) => return,
    };
    async_runtime::spawn_blocking(move || {
        flavours::set(&app, id, flavour);
        crate::laptops::refresh(&app);
    });
}

#[tauri::command]
pub fn remove_laptop(app: AppHandle, id: String) {
    let (Ok(peer), Some(sync)) = (id.parse::<EndpointId>(), app.try_state::<Sync>()) else {
        return;
    };
    sync.remove(peer);
    // It may be paired again one day, and should then go by its own name.
    prefs::change(&app, move |prefs| {
        prefs.nicknames.remove(&id);
    });
}

#[tauri::command]
pub async fn set_shortcut(app: AppHandle, shortcut: Keys) -> Answer {
    let asked = async_runtime::spawn_blocking(move || shortcut::change(&app, shortcut));
    asked.await.unwrap_or(Answer::InUse)
}

/// The apps with a window open now, without those that are ignored already.
#[tauri::command]
pub async fn open_apps(app: AppHandle) -> Vec<Named> {
    let listed = async_runtime::spawn_blocking(move || {
        let rules = prefs::get(&app).rules;
        let apps = chippy_sync::open_apps();
        let offered = apps.iter().filter(|app| !rules.ignores(app));
        offered.map(Named::from).collect()
    });
    listed.await.unwrap_or_default()
}

/// Starts or stops ignoring an app. Works for the ones the user added and for the password
/// managers that are ignored from the start.
#[tauri::command]
pub fn ignore_app(app: AppHandle, id: String, name: String, ignored: bool) {
    let chosen = App::new(&id, &name);
    prefs::change_rules(&app, move |rules| rules.set_ignored(&chosen, ignored));
}

#[tauri::command]
pub fn clear_history(app: AppHandle) {
    if let Some(sync) = app.try_state::<Sync>() {
        sync.clear_history();
    }
}

#[tauri::command]
pub fn set_start_at_login(app: AppHandle, enabled: bool) {
    async_runtime::spawn_blocking(move || {
        let is_on = system::set_start_at_login(&app, enabled);
        crate::pairing::show_start(&app, is_on);
        // Whatever Chippy would have done by itself, the user has decided now.
        prefs::change(&app, |prefs| prefs.has_set_start = true);
    });
}

#[tauri::command]
pub fn set_theme(app: AppHandle, theme: ThemeChoice) {
    prefs::change(&app, move |prefs| prefs.theme = theme);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The UI relies on these exact names. Its own tests draw the window from the same file.
    #[test]
    fn the_window_gets_the_shape_it_expects() {
        let view = View {
            platform: "windows",
            version: "0.1.0",
            this_laptop: ThisLaptop {
                name: "ThinkPad".into(),
                flavour: Flavour::SeaSalt,
            },
            laptops: vec![Laptop {
                id: "abc".into(),
                name: "MacBook".into(),
                flavour: Flavour::Paprika,
                connection: "offline",
            }],
            shortcut: Keys::default(),
            shortcut_problem: Some(Problem::Types),
            has_clips: true,
            update: Update { status: "idle" },
            settings: Choices {
                start_at_login: true,
                theme: ThemeChoice::Dark,
                excluded_apps: vec![Named::from(&App::new("Notes.exe", "Notes"))],
                password_managers: vec!["KeePassXC".into()],
                recorded_apps: vec![Named::from(&App::new("Bitwarden.exe", "Bitwarden"))],
            },
        };
        let expected: serde_json::Value =
            serde_json::from_str(include_str!("../shapes/settings.json")).unwrap();
        assert_eq!(serde_json::to_value(view).unwrap(), expected);
    }
}

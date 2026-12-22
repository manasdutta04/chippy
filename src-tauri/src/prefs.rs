//! What the user chose, saved between runs: what stays private, the shortcut, the theme and
//! what the laptops are called.

use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Mutex, PoisonError},
};

use chippy_sync::{Rules, Sync};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, Theme, async_runtime};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

use crate::{laptops, pairing, panel, settings, shortcut::Keys, store, system, tray};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    fn theme(self) -> Option<Theme> {
        match self {
            ThemeChoice::System => None,
            ThemeChoice::Light => Some(Theme::Light),
            ThemeChoice::Dark => Some(Theme::Dark),
        }
    }
}

/// The settings file. Older versions of it held only the rules, which is why they are not in
/// a group of their own.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    #[serde(flatten)]
    pub rules: Rules,
    /// The keys that open the panel, if not the usual ones.
    pub shortcut: Option<Keys>,
    pub theme: ThemeChoice,
    /// What this laptop is called, if not what the system calls it.
    pub name: Option<String>,
    /// What the user calls other laptops here, by their ID.
    pub nicknames: BTreeMap<String, String>,
    /// Chippy turned on starting at login once. Since then it is the user's to change.
    pub has_set_start: bool,
}

impl Prefs {
    pub fn laptop_name(&self) -> String {
        self.name.clone().unwrap_or_else(system::laptop_name)
    }
}

struct Saved {
    path: Option<PathBuf>,
    prefs: Mutex<Prefs>,
}

/// The settings from last time.
pub fn load(app: &AppHandle) -> Prefs {
    let path = store::path(app, "settings.json");
    let prefs = path.as_deref().map_or_else(
        || Ok(Prefs::default()),
        |path| store::read(path).map(Option::unwrap_or_default),
    );
    let prefs = prefs.unwrap_or_else(|error| {
        // The file may have named apps to ignore, so nothing is recorded until the user has
        // had a chance to do that again.
        tracing::error!(%error, "the settings are damaged, starting paused");
        app.dialog()
            .message(
                "Chippy could not read its settings, so sync is paused. If you had told Chippy \
                 to ignore any apps, do that again before you resume.",
            )
            .title("Chippy")
            .kind(MessageDialogKind::Warning)
            .show(|_| {});
        let mut prefs = Prefs::default();
        prefs.rules.paused = true;
        prefs
    });
    app.manage(Saved {
        path,
        prefs: Mutex::new(prefs.clone()),
    });
    app.set_theme(prefs.theme.theme());
    prefs
}

pub fn get(app: &AppHandle) -> Prefs {
    let saved = app.state::<Saved>();
    saved
        .prefs
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// Changes the settings, now and for next time, and lets everything that shows or uses them
/// know.
pub fn change(app: &AppHandle, edit: impl FnOnce(&mut Prefs) + Send + 'static) {
    let app = app.clone();
    // Not on the main thread, because this waits for the clipboard and the disk.
    async_runtime::spawn_blocking(move || {
        let Some(saved) = app.try_state::<Saved>() else {
            return;
        };
        let (before, after) = {
            let mut prefs = saved.prefs.lock().unwrap_or_else(PoisonError::into_inner);
            let before = prefs.clone();
            edit(&mut prefs);
            // The clipboard comes before the file, so that what is copied next already
            // falls under the new rules.
            if prefs.rules != before.rules
                && let Some(sync) = app.try_state::<Sync>()
                && let Err(error) = sync.set_rules(prefs.rules.clone())
            {
                tracing::error!(%error, "the clipboard did not take the new rules");
            }
            if let Some(path) = &saved.path
                && *prefs != before
                && let Err(error) = store::write(path, &*prefs)
            {
                tracing::error!(%error, "could not save the settings");
            }
            (before, prefs.clone())
        };
        apply(&app, &before, &after);
    });
}

/// Changes what stays private.
pub fn change_rules(app: &AppHandle, edit: impl FnOnce(&mut Rules) + Send + 'static) {
    change(app, |prefs| edit(&mut prefs.rules));
}

fn apply(app: &AppHandle, before: &Prefs, after: &Prefs) {
    if after.rules != before.rules {
        tray::show_rules(app, &after.rules);
        panel::show_rules(app, &after.rules);
    }
    if after.name != before.name {
        let name = after.laptop_name();
        if let Some(sync) = app.try_state::<Sync>() {
            sync.rename(&name);
        }
        pairing::set_name(app, &name);
        panel::set_name(app, &name);
    }
    if after.nicknames != before.nicknames {
        laptops::refresh(app);
    }
    if after.theme != before.theme {
        app.set_theme(after.theme.theme());
    }
    settings::refresh(app);
}

#[cfg(test)]
mod tests {
    use chippy_sync::App;

    use super::*;

    #[test]
    fn a_settings_file_from_before_still_reads() {
        // What M2 wrote: only the rules.
        let old = r#"{ "paused": true, "ignored": [{ "id": "notes.exe", "name": "Notes" }], "allowed": [] }"#;
        let prefs: Prefs = serde_json::from_str(old).unwrap();
        assert!(prefs.rules.paused);
        assert!(prefs.rules.ignores(&App::new("Notes.exe", "")));
        assert_eq!(prefs.theme, ThemeChoice::System);
        assert!(prefs.shortcut.is_none() && prefs.name.is_none());

        let mut prefs = Prefs {
            theme: ThemeChoice::Dark,
            name: Some("Desk".into()),
            nicknames: BTreeMap::from([("abc".into(), "Mac".into())]),
            ..Prefs::default()
        };
        prefs
            .rules
            .set_ignored(&App::new("notes.exe", "Notes"), true);
        let saved = serde_json::to_value(&prefs).unwrap();
        // The rules stay where they were, so an older Chippy still finds them.
        assert_eq!(saved["paused"], false);
        assert_eq!(saved["ignored"][0]["id"], "notes.exe");
        assert_eq!(saved["theme"], "dark");
        assert!(serde_json::from_value::<Prefs>(saved).unwrap() == prefs);
        assert_eq!(prefs.laptop_name(), "Desk");
    }
}

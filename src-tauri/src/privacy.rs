//! What the user keeps private: whether sync is paused, and which apps are ignored.

use std::{
    path::PathBuf,
    sync::{Mutex, PoisonError},
};

use chippy_sync::{Rules, Sync};
use tauri::{AppHandle, Manager, async_runtime};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

use crate::{panel, store, tray};

struct Saved {
    path: Option<PathBuf>,
    rules: Mutex<Rules>,
}

/// The rules from last time.
pub fn load(app: &AppHandle) -> Rules {
    let path = store::path(app, "settings.json");
    let rules = path.as_deref().map_or_else(
        || Ok(Rules::default()),
        |path| store::read(path).map(Option::unwrap_or_default),
    );
    let rules = rules.unwrap_or_else(|error| {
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
        let mut rules = Rules::default();
        rules.paused = true;
        rules
    });
    app.manage(Saved {
        path,
        rules: Mutex::new(rules.clone()),
    });
    tray::show_rules(app, &rules);
    panel::show_rules(app, &rules);
    rules
}

/// Changes the rules, now and for next time.
pub fn change(app: &AppHandle, edit: impl FnOnce(&mut Rules) + Send + 'static) {
    let app = app.clone();
    // Not on the main thread, because this waits for the clipboard and the disk.
    async_runtime::spawn_blocking(move || {
        let (Some(sync), Some(saved)) = (app.try_state::<Sync>(), app.try_state::<Saved>()) else {
            return;
        };
        let mut rules = saved.rules.lock().unwrap_or_else(PoisonError::into_inner);
        edit(&mut rules);
        if let Err(error) = sync.set_rules(rules.clone()) {
            tracing::error!(%error, "the clipboard did not take the new rules");
        }
        if let Some(path) = &saved.path
            && let Err(error) = store::write(path, &*rules)
        {
            tracing::error!(%error, "could not save the settings");
        }
        tray::show_rules(&app, &rules);
        panel::show_rules(&app, &rules);
    });
}

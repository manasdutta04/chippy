//! What is never recorded or shared, whatever is on the clipboard.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::look::is_invisible;

/// Ignored until the user says otherwise, because not all of them mark what they copy as
/// private. Windows apps go by file name and Mac apps by bundle ID. Checked against the package
/// lists of Scoop and Homebrew, except those marked with a star.
const PASSWORD_MANAGERS: &[(&str, &str)] = &[
    // Windows
    ("1password.exe", "1Password"),
    ("authpass.exe", "AuthPass"),
    ("bitwarden.exe", "Bitwarden"),
    ("buttercup.exe", "Buttercup"),
    ("dashlane.exe", "Dashlane"), // *
    ("enpass.exe", "Enpass"),
    ("keepass.exe", "KeePass"),
    ("keepassxc.exe", "KeePassXC"),
    ("keeperpasswordmanager.exe", "Keeper"), // *
    ("keeweb.exe", "KeeWeb"),
    ("nordpass.exe", "NordPass"),
    ("protonpass.exe", "Proton Pass"),
    ("robotaskbaricon.exe", "RoboForm"), // *
    // macOS
    ("com.1password.1password", "1Password"),
    ("com.agilebits.onepassword7", "1Password"),
    ("com.apple.keychainaccess", "Keychain Access"), // *
    ("com.apple.passwords", "Passwords"),            // *
    ("com.bitwarden.desktop", "Bitwarden"),
    ("com.hicknhacksoftware.macpass", "MacPass"),
    ("com.keepersecurity.passwordmanager", "Keeper"),
    ("com.lastpass.lastpass", "LastPass"),
    ("com.lastpass.lastpassmacdesktop", "LastPass"),
    ("com.nordsec.nordpass", "NordPass"),
    ("com.sibersystems.roboform", "RoboForm"),
    ("com.sibersystems.roboformmac", "RoboForm"),
    ("in.sinew.enpass-desktop", "Enpass"),
    ("me.proton.pass.electron", "Proton Pass"),
    ("net.antelle.keeweb", "KeeWeb"),
    ("org.keepassx.keepassxc", "KeePassXC"),
    ("org.keepassxc.keepassxc", "KeePassXC"),
    ("pw.buttercup.desktop", "Buttercup"),
];

const MAX_NAME_CHARS: usize = 40;

/// Text from elsewhere that is safe to show as a name: one line, no invisible direction
/// changes, not too long. Empty if nothing is left.
pub fn clean_name(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|&c| !is_invisible(c))
        .take(MAX_NAME_CHARS)
        .collect();
    name.trim().to_owned()
}

/// An app that something was copied from.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct App {
    id: String,
    name: String,
}

impl App {
    /// `id` is a file name on Windows and a bundle ID on macOS. Capitals do not matter in it.
    pub fn new(id: &str, name: &str) -> Self {
        let name = clean_name(name);
        App {
            id: id.to_lowercase(),
            name: if name.is_empty() {
                clean_name(id)
            } else {
                name
            },
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

/// Which apps someone uses is their business, so this never prints one.
impl fmt::Debug for App {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("App(hidden)")
    }
}

/// The user's choices about what stays private. Saved between runs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    /// While paused nothing is recorded, sent or received.
    pub paused: bool,
    /// Added by the user.
    ignored: Vec<App>,
    /// IDs of password managers that the user wants recorded after all. Kept apart from
    /// `ignored`, so that additions to the built-in list reach everyone.
    allowed: Vec<String>,
}

impl Rules {
    pub fn ignores(&self, app: &App) -> bool {
        let is = |id: &str| id.eq_ignore_ascii_case(&app.id);
        self.ignored.iter().any(|other| is(&other.id))
            || (PASSWORD_MANAGERS.iter().any(|(id, _)| is(id))
                && !self.allowed.iter().any(|id| is(id)))
    }

    /// The apps that the user added.
    pub fn added(&self) -> &[App] {
        &self.ignored
    }

    /// The password managers that are ignored without the user having said so, and those
    /// that the user wants recorded after all. On Windows an app goes by its file name, so
    /// `on_windows` picks the half of the list that can occur at all.
    pub fn password_managers(&self, on_windows: bool) -> (Vec<App>, Vec<App>) {
        let here = PASSWORD_MANAGERS
            .iter()
            .filter(|(id, _)| id.ends_with(".exe") == on_windows)
            .map(|(id, name)| App::new(id, name));
        here.partition(|app| self.ignores(app))
    }

    pub fn set_ignored(&mut self, app: &App, ignored: bool) {
        self.ignored.retain(|other| other.id != app.id);
        self.allowed.retain(|id| *id != app.id);
        if self.ignores(app) == ignored {
            return;
        }
        if ignored {
            self.ignored.push(app.clone());
        } else {
            self.allowed.push(app.id.clone());
        }
    }

    /// Whether something that came from any of these apps may be read at all.
    pub fn permit<'a>(&self, sources: impl IntoIterator<Item = &'a App>) -> bool {
        !self.paused && !sources.into_iter().any(|app| self.ignores(app))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_managers_are_ignored_from_the_start() {
        let rules = Rules::default();
        for (id, ignored) in [
            ("KeePassXC.exe", true),
            ("1Password.exe", true),
            ("com.apple.Passwords", true),
            ("org.keepassxc.keepassxc", true),
            ("notepad.exe", false),
            ("not-keepassxc.exe", false),
        ] {
            assert_eq!(rules.ignores(&App::new(id, "")), ignored, "{id}");
        }
        let lower_case = |(id, _): &(&str, &str)| id.to_lowercase() == *id;
        assert!(PASSWORD_MANAGERS.iter().all(lower_case));
    }

    #[test]
    fn the_lists_say_what_is_ignored_and_why() {
        let mut rules = Rules::default();
        let (ignored, allowed) = rules.password_managers(true);
        assert!(allowed.is_empty() && rules.added().is_empty());
        assert!(ignored.iter().all(|app| app.id().ends_with(".exe")));
        assert!(ignored.iter().any(|app| app.name() == "KeePassXC"));
        let (on_a_mac, _) = rules.password_managers(false);
        assert!(on_a_mac.iter().all(|app| !app.id().ends_with(".exe")));
        assert_eq!(ignored.len() + on_a_mac.len(), PASSWORD_MANAGERS.len());

        rules.set_ignored(&App::new("KeePassXC.exe", ""), false);
        rules.set_ignored(&App::new("Notes.exe", "Notes"), true);
        let (ignored, allowed) = rules.password_managers(true);
        assert!(ignored.iter().all(|app| app.name() != "KeePassXC"));
        assert_eq!(allowed.len(), 1);
        assert_eq!(allowed[0].name(), "KeePassXC");
        assert_eq!(rules.added().len(), 1);
        assert_eq!(rules.added()[0].name(), "Notes");
    }

    #[test]
    fn the_user_decides_which_apps_are_ignored() {
        let mut rules = Rules::default();
        for id in ["Notepad.exe", "KeePassXC.exe"] {
            let app = App::new(id, "");
            let at_first = rules.ignores(&app);
            for ignored in [true, false, false, true, true, at_first] {
                rules.set_ignored(&app, ignored);
                assert_eq!(rules.ignores(&app), ignored, "{id}");
            }
        }
        assert_eq!(rules, Rules::default(), "nothing is left behind");
    }

    #[test]
    fn one_ignored_app_is_enough_and_pausing_stops_everything() {
        let (notes, vault) = (App::new("notes.exe", ""), App::new("keepass.exe", ""));
        let mut rules = Rules::default();
        assert!(rules.permit([]));
        assert!(rules.permit([&notes]));
        assert!(!rules.permit([&notes, &vault]));
        rules.paused = true;
        assert!(!rules.permit([]));
        assert!(!rules.permit([&notes]));
    }

    #[test]
    fn names_are_made_safe_to_show() {
        assert_eq!(clean_name("  Mac\nBook\u{202e} "), "MacBook");
        assert_eq!(clean_name("\u{7}"), "");
        assert_eq!(clean_name(&"é".repeat(200)).chars().count(), 40);
        assert_eq!(App::new("Tool.exe", " \n").name(), "Tool.exe");
        assert!(!format!("{:?}", App::new("Tool.exe", "Tool")).contains("ool"));
    }
}

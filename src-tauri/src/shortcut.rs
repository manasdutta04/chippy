//! The keys that open the panel from anywhere.

use std::{
    str::FromStr,
    sync::{Mutex, PoisonError},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::{pairing, panel, paste, place::Anchor, prefs, settings};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Modifier {
    Ctrl,
    Alt,
    Shift,
    Meta,
}

/// A shortcut the way the UI writes it. The same as `Shortcut` in `src/core/types.ts`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keys {
    modifiers: Vec<Modifier>,
    /// What a browser calls the key, such as `KeyV`.
    code: String,
}

impl Default for Keys {
    /// Ctrl+Alt+V, which a Mac calls Control+Option+V.
    fn default() -> Self {
        Keys {
            modifiers: vec![Modifier::Ctrl, Modifier::Alt],
            code: "KeyV".into(),
        }
    }
}

/// Why the shortcut does not open Chippy.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Problem {
    /// Another app has it.
    InUse,
    /// It types a character on this keyboard.
    Types,
}

/// What became of a wish for other keys.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Answer {
    Saved,
    InUse,
    Types,
    /// Not keys that make a shortcut. The window does not offer these.
    Unusable,
}

impl Keys {
    fn has(&self, modifier: Modifier) -> bool {
        self.modifiers.contains(&modifier)
    }

    /// The same keys for the system, if they make a shortcut that does not get in the way of
    /// typing: a letter, digit, function or arrow key, Space or Insert, with Ctrl, Alt or the
    /// system's own key.
    fn shortcut(&self) -> Option<Shortcut> {
        let code = self.code.as_str();
        let (kind, rest) = code.split_at_checked(code.len().min(3))?;
        let is_usable = match (kind, rest) {
            ("Key", letter) => letter.len() == 1 && letter.chars().all(|c| c.is_ascii_uppercase()),
            ("Dig", digit) => digit.strip_prefix("it").is_some_and(is_a_digit),
            ("Arr", _) => ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].contains(&code),
            _ => {
                ["Space", "Insert"].contains(&code)
                    || code.strip_prefix('F').is_some_and(|number| {
                        number.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n))
                    })
            }
        };
        let frees_typing = [Modifier::Ctrl, Modifier::Alt, Modifier::Meta]
            .into_iter()
            .any(|modifier| self.has(modifier));
        if !is_usable || !frees_typing {
            return None;
        }
        let mut modifiers = Modifiers::empty();
        for (modifier, flag) in [
            (Modifier::Ctrl, Modifiers::CONTROL),
            (Modifier::Alt, Modifiers::ALT),
            (Modifier::Shift, Modifiers::SHIFT),
            (Modifier::Meta, Modifiers::SUPER),
        ] {
            if self.has(modifier) {
                modifiers |= flag;
            }
        }
        Some(Shortcut::new(Some(modifiers), Code::from_str(code).ok()?))
    }

    /// Whether these keys type a character on one of the user's keyboard layouts. On many
    /// layouts the right Alt key counts as Ctrl+Alt and reaches a third character on a key.
    fn types_a_character(&self) -> bool {
        if !(self.has(Modifier::Ctrl) && self.has(Modifier::Alt)) || self.has(Modifier::Meta) {
            return false;
        }
        // Windows numbers letters, digits and Space as the characters they are.
        let key = match self.code.as_str() {
            "Space" => Some(b' '),
            code => code
                .strip_prefix("Key")
                .or_else(|| code.strip_prefix("Digit"))
                .and_then(|key| key.bytes().next()),
        };
        key.is_some_and(|key| paste::types_a_character(u16::from(key), self.has(Modifier::Shift)))
    }
}

fn is_a_digit(text: &str) -> bool {
    text.len() == 1 && text.chars().all(|c| c.is_ascii_digit())
}

pub struct Current(Mutex<(Keys, Option<Problem>)>);

fn register(app: &AppHandle, keys: &Keys) -> Result<Shortcut, Answer> {
    let shortcut = keys.shortcut().ok_or(Answer::Unusable)?;
    if keys.types_a_character() {
        return Err(Answer::Types);
    }
    let registered = app
        .global_shortcut()
        .on_shortcut(shortcut, |app, _, event| {
            if event.state == ShortcutState::Pressed {
                panel::toggle(app, Anchor::Centre);
            }
        });
    // The system does not say more than that it refused.
    registered.map(|()| shortcut).map_err(|_| Answer::InUse)
}

fn show(app: &AppHandle, keys: &Keys, problem: Option<Problem>) {
    if let Some(current) = app.try_state::<Current>() {
        *current.0.lock().unwrap_or_else(PoisonError::into_inner) = (keys.clone(), problem);
    }
    panel::show_shortcut(app, keys, problem);
    pairing::show_shortcut(app, problem.is_none().then(|| keys.clone()));
    settings::refresh(app);
}

/// The keys in use, and what is wrong with them if anything.
pub fn current(app: &AppHandle) -> (Keys, Option<Problem>) {
    let current = app.state::<Current>();
    let current = current.0.lock().unwrap_or_else(PoisonError::into_inner);
    current.clone()
}

/// Says which keys are wanted, before anything can ask. They do nothing until `start`.
pub fn prepare(app: &AppHandle, saved: Option<Keys>) {
    app.manage(Current(Mutex::new((saved.unwrap_or_default(), None))));
}

/// Asks the system for the keys. Call once, not on the main thread.
pub fn start(app: &AppHandle) {
    let (keys, _) = current(app);
    let problem = match register(app, &keys) {
        Ok(_) => None,
        Err(Answer::Types) => Some(Problem::Types),
        Err(_) => Some(Problem::InUse),
    };
    if let Some(problem) = problem {
        tracing::warn!(?problem, "the shortcut is not available");
    }
    show(app, &keys, problem);
}

/// Takes other keys, if the system lets Chippy have them. Otherwise the old ones stay. Not
/// for the main thread.
pub fn change(app: &AppHandle, keys: Keys) -> Answer {
    let (old, old_problem) = current(app);
    if keys == old && old_problem.is_none() {
        return Answer::Saved;
    }
    if let Err(answer) = register(app, &keys) {
        return answer;
    }
    if old_problem.is_none()
        && let Some(old) = old.shortcut()
        && let Err(error) = app.global_shortcut().unregister(old)
    {
        tracing::warn!(%error, "could not give the old shortcut back");
    }
    show(app, &keys, None);
    let saved = (keys != Keys::default()).then_some(keys);
    prefs::change(app, move |prefs| prefs.shortcut = saved);
    Answer::Saved
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(modifiers: &[Modifier], code: &str) -> Keys {
        Keys {
            modifiers: modifiers.to_vec(),
            code: code.into(),
        }
    }

    #[test]
    fn only_keys_that_leave_typing_alone_make_a_shortcut() {
        use Modifier::{Alt, Ctrl, Meta, Shift};
        let usual = Keys::default().shortcut().unwrap();
        assert_eq!(
            usual,
            Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyV)
        );
        for code in ["KeyA", "Digit0", "F1", "F24", "ArrowUp", "Space", "Insert"] {
            assert!(keys(&[Ctrl], code).shortcut().is_some(), "{code}");
            assert!(keys(&[Shift], code).shortcut().is_none(), "Shift+{code}");
            assert!(keys(&[], code).shortcut().is_none(), "{code} alone");
        }
        let all = keys(&[Ctrl, Alt, Shift, Meta], "KeyB").shortcut().unwrap();
        assert_eq!(
            all.mods,
            Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT | Modifiers::SUPER
        );
        for code in [
            "",
            "K",
            "Key",
            "Keyv",
            "KeyVV",
            "Digit",
            "Digit12",
            "F0",
            "F25",
            "Fx",
            "Enter",
            "Escape",
            "Tab",
            "ArrowNowhere",
            "Backspace",
            "é",
        ] {
            assert!(keys(&[Ctrl, Alt], code).shortcut().is_none(), "{code}");
        }
    }

    /// The UI relies on these exact names.
    #[test]
    fn the_ui_and_the_file_know_these_words() {
        let usual = serde_json::json!({ "modifiers": ["ctrl", "alt"], "code": "KeyV" });
        assert_eq!(serde_json::to_value(Keys::default()).unwrap(), usual);
        assert_eq!(
            serde_json::from_value::<Keys>(usual).unwrap(),
            Keys::default()
        );
        let answers = [
            Answer::Saved,
            Answer::InUse,
            Answer::Types,
            Answer::Unusable,
        ];
        assert_eq!(
            serde_json::to_value(answers).unwrap(),
            serde_json::json!(["saved", "in-use", "types", "unusable"])
        );
        let problems = serde_json::to_value([Problem::InUse, Problem::Types]).unwrap();
        assert_eq!(problems, serde_json::json!(["in-use", "types"]));
    }

    #[test]
    fn keys_without_ctrl_and_alt_are_never_asked_about() {
        use Modifier::{Alt, Ctrl, Meta};
        assert!(!keys(&[Ctrl], "KeyV").types_a_character());
        assert!(!keys(&[Alt], "KeyV").types_a_character());
        assert!(!keys(&[Ctrl, Alt, Meta], "KeyV").types_a_character());
        assert!(!keys(&[Ctrl, Alt], "F5").types_a_character());
        assert!(!keys(&[Ctrl, Alt], "ArrowUp").types_a_character());
    }
}

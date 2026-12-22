//! Which colour marks which laptop.

use std::{
    collections::BTreeMap,
    sync::{Mutex, PoisonError},
};

use chippy_net::{EndpointId, PeerStatus};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::store;

/// The same names as `FLAVOURS` in `src/core/types.ts`, in the order they are given out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Flavour {
    SeaSalt,
    Paprika,
    Vinegar,
    Mustard,
}

const ORDER: [Flavour; 4] = [
    Flavour::SeaSalt,
    Flavour::Paprika,
    Flavour::Vinegar,
    Flavour::Mustard,
];

/// Saved between runs, so a laptop keeps its colour.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Flavours {
    /// `None` until this laptop is paired.
    mine: Option<Flavour>,
    /// The user chose this laptop's flavour, so it is not worked out again.
    is_chosen: bool,
    laptops: BTreeMap<String, Flavour>,
}

impl Flavours {
    pub fn mine(&self) -> Flavour {
        self.mine.unwrap_or(ORDER[0])
    }

    pub fn of(&self, id: EndpointId) -> Flavour {
        let known = self.laptops.get(&id.to_string());
        known.copied().unwrap_or_else(|| self.next())
    }

    /// Gives each paired laptop a flavour and forgets those that are gone.
    ///
    /// Two laptops that pair for the first time both go by their IDs, so both screens show
    /// the same colours. Nothing is sent to make them agree, so with three or more laptops
    /// they can differ.
    fn assign(&mut self, me: EndpointId, paired: &[EndpointId]) {
        let paired: Vec<(String, EndpointId)> =
            paired.iter().map(|id| (id.to_string(), *id)).collect();
        self.laptops
            .retain(|known, _| paired.iter().any(|(id, _)| id == known));
        // With nothing paired the next pairing starts afresh, unless the user chose.
        if paired.is_empty() && !self.is_chosen {
            self.mine = None;
        }
        for (name, id) in paired {
            if self.laptops.contains_key(&name) {
                continue;
            }
            let flavour = match self.mine {
                Some(_) => self.next(),
                None => {
                    let [lower, higher] = [ORDER[0], ORDER[1]];
                    let (mine, theirs) = if me < id {
                        (lower, higher)
                    } else {
                        (higher, lower)
                    };
                    self.mine = Some(mine);
                    theirs
                }
            };
            self.laptops.insert(name, flavour);
        }
    }

    fn choose(&mut self, id: Option<EndpointId>, flavour: Flavour) {
        match id {
            None => {
                self.mine = Some(flavour);
                self.is_chosen = true;
            }
            Some(id) => {
                self.laptops.insert(id.to_string(), flavour);
            }
        }
    }

    /// The first flavour that nothing has yet, or else the one used least.
    fn next(&self) -> Flavour {
        let uses = |flavour: &Flavour| {
            let laptops = self.laptops.values().filter(|used| *used == flavour);
            laptops.count() + usize::from(self.mine() == *flavour)
        };
        ORDER.into_iter().min_by_key(uses).unwrap_or(ORDER[0])
    }
}

pub struct Saved(Mutex<Flavours>);

pub fn load(app: &AppHandle) {
    let saved = store::path(app, "flavours.json").map_or(Ok(None), |path| store::read(&path));
    // Colours are worked out again if the file cannot be read.
    app.manage(Saved(Mutex::new(saved.ok().flatten().unwrap_or_default())));
}

pub fn get(app: &AppHandle) -> Flavours {
    let saved = app.state::<Saved>();
    saved
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

/// The user chose a colour, for this laptop or for another one. Only this laptop shows it.
pub fn set(app: &AppHandle, id: Option<EndpointId>, flavour: Flavour) {
    let saved = app.state::<Saved>();
    let mut flavours = saved.0.lock().unwrap_or_else(PoisonError::into_inner);
    flavours.choose(id, flavour);
    save(app, &flavours);
}

fn save(app: &AppHandle, flavours: &Flavours) {
    if let Some(path) = store::path(app, "flavours.json")
        && let Err(error) = store::write(&path, flavours)
    {
        tracing::error!(%error, "could not save the flavours");
    }
}

/// Call when the paired laptops change, before anything shows them.
pub fn update(app: &AppHandle, me: EndpointId, peers: &[PeerStatus]) {
    let saved = app.state::<Saved>();
    let mut flavours = saved.0.lock().unwrap_or_else(PoisonError::into_inner);
    let before = flavours.clone();
    let paired: Vec<EndpointId> = peers.iter().map(|status| status.peer.id).collect();
    flavours.assign(me, &paired);
    if *flavours != before {
        save(app, &flavours);
    }
}

#[cfg(test)]
mod tests {
    use chippy_net::SecretKey;

    use super::*;

    fn ids<const N: usize>() -> [EndpointId; N] {
        let mut ids = [(); N].map(|()| SecretKey::generate().public());
        ids.sort();
        ids
    }

    #[test]
    fn two_laptops_agree_without_talking() {
        let [low, high] = ids();
        let (mut on_low, mut on_high) = (Flavours::default(), Flavours::default());
        assert_eq!(on_low.mine(), Flavour::SeaSalt, "before pairing");
        on_low.assign(low, &[high]);
        on_high.assign(high, &[low]);
        assert_eq!(on_low.mine(), Flavour::SeaSalt);
        assert_eq!(on_low.of(high), Flavour::Paprika);
        assert_eq!(on_high.mine(), Flavour::Paprika);
        assert_eq!(on_high.of(low), Flavour::SeaSalt);
    }

    #[test]
    fn a_laptop_keeps_its_flavour_and_new_ones_take_what_is_free() {
        let [a, b, c, d, e] = ids();
        let mut flavours = Flavours::default();
        flavours.assign(c, &[a]);
        assert_eq!(
            (flavours.mine(), flavours.of(a)),
            (Flavour::Paprika, Flavour::SeaSalt)
        );
        flavours.assign(c, &[a, b, d]);
        assert_eq!(flavours.of(a), Flavour::SeaSalt, "unchanged");
        let (of_b, of_d) = (flavours.of(b), flavours.of(d));
        assert_eq!([of_b, of_d], [Flavour::Vinegar, Flavour::Mustard]);

        // A fifth has to share, and one that leaves frees its flavour.
        flavours.assign(c, &[a, b, d, e]);
        assert!(ORDER.contains(&flavours.of(e)));
        flavours.assign(c, &[b, d, e]);
        flavours.assign(c, &[b, d, e, a]);
        assert_eq!((flavours.of(b), flavours.of(d)), (of_b, of_d));

        // With nothing paired it starts again.
        flavours.assign(c, &[]);
        assert_eq!(flavours, Flavours::default());
    }

    #[test]
    fn what_the_user_chose_stays() {
        let [a, b, c] = ids();
        let mut flavours = Flavours::default();
        flavours.assign(a, &[b]);
        flavours.choose(None, Flavour::Mustard);
        flavours.choose(Some(b), Flavour::Vinegar);
        flavours.assign(a, &[b, c]);
        assert_eq!(
            (flavours.mine(), flavours.of(b)),
            (Flavour::Mustard, Flavour::Vinegar)
        );
        assert_eq!(
            flavours.of(c),
            Flavour::SeaSalt,
            "the first one that is free"
        );
        // This laptop keeps its colour when nothing is paired. The others start afresh.
        flavours.assign(a, &[]);
        assert_eq!(flavours.mine(), Flavour::Mustard);
        flavours.assign(a, &[b]);
        assert_eq!(flavours.of(b), Flavour::SeaSalt);
    }

    #[test]
    fn the_ui_knows_these_names() {
        let names = serde_json::to_value(ORDER).unwrap();
        let expected = ["sea-salt", "paprika", "vinegar", "mustard"];
        assert_eq!(names, serde_json::json!(expected));
        let mut flavours = Flavours::default();
        let [a, b] = ids();
        flavours.assign(a, &[b]);
        let saved = serde_json::to_string(&flavours).unwrap();
        assert_eq!(serde_json::from_str::<Flavours>(&saved).unwrap(), flavours);
    }
}

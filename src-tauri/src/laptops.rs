//! The paired laptops as they are shown: by the name the user gave them, if any.

use std::sync::{Mutex, PoisonError};

use chippy_net::{EndpointId, PeerStatus};
use chippy_sync::Status;
use tauri::{AppHandle, Manager};

use crate::{flavours, pairing, panel, prefs, settings, store::PeerSaver, system, tray};

pub struct Laptops {
    me: EndpointId,
    saver: PeerSaver,
    /// As the laptops call themselves.
    peers: Mutex<Vec<PeerStatus>>,
}

impl Laptops {
    pub fn new(me: EndpointId, saver: PeerSaver) -> Self {
        Laptops {
            me,
            saver,
            peers: Mutex::new(Vec::new()),
        }
    }
}

/// Something happened in sync. Runs on background threads.
pub fn on_status(app: &AppHandle, status: Status) {
    let laptops = app.state::<Laptops>();
    match status {
        Status::Peers(peers) => {
            laptops.saver.save(&peers);
            // First, so that everything below shows the same colours.
            flavours::update(app, laptops.me, &peers);
            let mut known = laptops.peers.lock().unwrap_or_else(PoisonError::into_inner);
            known.clone_from(&peers);
            drop(known);
            show(app, &Status::Peers(named(app, peers)));
        }
        status => {
            if matches!(status, Status::Paired(_)) {
                start_at_login_once(app);
            }
            show(app, &status);
        }
    }
}

/// A name or a colour changed.
pub fn refresh(app: &AppHandle) {
    show(app, &Status::Peers(shown(app)));
}

/// The paired laptops with the names the user gave them.
pub fn shown(app: &AppHandle) -> Vec<PeerStatus> {
    let peers = match app.try_state::<Laptops>() {
        Some(laptops) => laptops
            .peers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone(),
        None => Vec::new(),
    };
    named(app, peers)
}

fn named(app: &AppHandle, mut peers: Vec<PeerStatus>) -> Vec<PeerStatus> {
    let nicknames = prefs::get(app).nicknames;
    for status in &mut peers {
        if let Some(name) = nicknames.get(&status.peer.id.to_string()) {
            status.peer.name.clone_from(name);
        }
    }
    peers
}

fn show(app: &AppHandle, status: &Status) {
    tray::update(app, status);
    pairing::update(app, status);
    panel::update(app, status);
    settings::refresh(app);
}

/// Someone who has paired a laptop means to use Chippy, and it only works while it runs. So
/// the first time, Chippy sets itself to start at login. The window that confirms the pairing
/// says so, and after that the setting is the user's.
fn start_at_login_once(app: &AppHandle) {
    // A build made for trying things out would put itself there in place of the real one.
    if cfg!(debug_assertions) || prefs::get(app).has_set_start {
        return;
    }
    let is_on = system::set_start_at_login(app, true);
    pairing::show_start(app, is_on);
    prefs::change(app, |prefs| prefs.has_set_start = true);
}

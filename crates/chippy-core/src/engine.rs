use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    sync::Arc,
    time::Duration,
};

use crate::{Body, Clip, ClipId, ClipKey, LaptopId, MAX_TEXT_BYTES, Time};

pub const HISTORY_LIMIT: usize = 6;

/// Clips kept for a laptop that is offline.
const OFFLINE_LIMIT: usize = 6;
/// Clips that may wait for an acknowledgement while connected. Far above normal use.
const IN_FLIGHT_LIMIT: usize = 256;
/// A clip older than this goes to history without replacing the clipboard.
const FRESH: Duration = Duration::from_secs(120);
/// The network delay is only known roughly, so ages cannot order copies this close together.
/// [`Clip::order`] does, and then laptop ID, so both laptops pick the same winner.
const SIMULTANEOUS: Duration = Duration::from_millis(100);
/// How long after a write the same text is taken for that write coming back to us.
const ECHO: Duration = Duration::from_secs(2);
const SEEN_LIMIT: usize = 1024;
/// How long a removed clip can be brought back. After that it is forgotten.
const UNDO: Duration = Duration::from_secs(10);

/// Something changed on this laptop's clipboard.
#[derive(Clone, Debug)]
pub enum LocalChange {
    Copied(Body),
    /// Text over the limit, which stays on this laptop.
    TooLarge,
    /// Content Chippy leaves alone: private, copied while paused, or not text. Like
    /// `TooLarge` it still counts as the user's newest copy, so nothing older may replace it.
    Other,
}

#[derive(Clone, Debug)]
pub enum Action {
    Send { to: LaptopId, clip: Arc<Clip> },
    WriteClipboard(Body),
}

/// What is on the clipboard now, as far as Chippy knows.
struct Current {
    /// `None` for content Chippy leaves alone.
    clip: Option<Arc<Clip>>,
    copied_at: Time,
}

#[derive(Default)]
struct Peer {
    connected: bool,
    /// Sent or waiting to be sent, and not yet acknowledged. Oldest first.
    outbox: VecDeque<Arc<Clip>>,
}

struct Removed {
    clip: Arc<Clip>,
    at: Time,
    /// The laptops that had not received it yet.
    waiting: Vec<LaptopId>,
}

/// The sync rules for one laptop.
pub struct Engine {
    me: LaptopId,
    session: u64,
    copies: u64,
    highest_order: u64,
    current: Option<Current>,
    last_write: Option<(Body, Time)>,
    /// Newest first, with no two clips the same.
    history: Vec<Arc<Clip>>,
    removed: Option<Removed>,
    peers: BTreeMap<LaptopId, Peer>,
    seen: Seen,
}

impl Engine {
    /// `session` must be random for each run of the app.
    pub fn new(me: LaptopId, session: u64) -> Self {
        Engine {
            me,
            session,
            copies: 0,
            highest_order: 0,
            current: None,
            last_write: None,
            history: Vec::new(),
            removed: None,
            peers: BTreeMap::new(),
            seen: Seen::default(),
        }
    }

    /// Recent clips, newest first.
    pub fn history(&self) -> &[Arc<Clip>] {
        &self.history
    }

    pub fn add_peer(&mut self, id: LaptopId) {
        self.peers.entry(id).or_default();
    }

    /// Forgets a laptop, and with it the clips that came from it. Nothing would say any more
    /// whose they were.
    pub fn remove_peer(&mut self, id: LaptopId) {
        self.peers.remove(&id);
        self.history.retain(|clip| clip.origin != id);
        self.removed.take_if(|removed| removed.clip.origin == id);
    }

    /// Takes a clip out of the history here. Laptops that do not have it yet will not get it.
    /// Neither the clipboard nor what other laptops already have is touched.
    pub fn remove_clip(&mut self, now: Time, key: ClipKey) {
        let Some(index) = self.history.iter().position(|clip| clip.key() == key) else {
            return;
        };
        let clip = self.history.remove(index);
        let mut waiting = Vec::new();
        for (&id, peer) in &mut self.peers {
            let before = peer.outbox.len();
            peer.outbox.retain(|other| other.key() != key);
            if peer.outbox.len() < before {
                waiting.push(id);
            }
        }
        self.removed = Some(Removed {
            clip,
            at: now,
            waiting,
        });
    }

    /// Brings back the clip that was removed last.
    pub fn undo_remove(&mut self, now: Time) -> Vec<Action> {
        self.forget_removed(now);
        let Some(Removed { clip, waiting, .. }) = self.removed.take() else {
            return Vec::new();
        };
        self.remember(clip.clone());
        let mut actions = Vec::new();
        for to in waiting {
            if let Some(peer) = self.peers.get_mut(&to) {
                peer.queue(clip.clone());
                if peer.connected {
                    let clip = clip.clone();
                    actions.push(Action::Send { to, clip });
                }
            }
        }
        actions
    }

    /// Empties the list here. As with one removed clip, laptops that have not received a clip
    /// yet will not get it, and the clipboard is not touched.
    pub fn clear_history(&mut self) {
        self.history.clear();
        self.removed = None;
        for peer in self.peers.values_mut() {
            peer.outbox.clear();
        }
    }

    /// Call this now and then, so that a removed clip does not stay in memory.
    pub fn forget_removed(&mut self, now: Time) {
        self.removed.take_if(|removed| now.since(removed.at) > UNDO);
    }

    /// The clipboard changed on this laptop.
    pub fn local_change(&mut self, now: Time, change: LocalChange) -> Vec<Action> {
        let body = match change {
            LocalChange::Copied(body) if fits(&body) => body,
            LocalChange::Copied(_) | LocalChange::TooLarge | LocalChange::Other => {
                self.current = Some(Current {
                    clip: None,
                    copied_at: now,
                });
                return Vec::new();
            }
        };
        if self.is_echo(now, &body) {
            return Vec::new();
        }

        self.copies += 1;
        self.highest_order = self.highest_order.saturating_add(1);
        let clip = Arc::new(Clip {
            id: ClipId {
                session: self.session,
                number: self.copies,
            },
            origin: self.me,
            copied_at: now,
            order: self.highest_order,
            body,
        });
        self.remember(clip.clone());
        self.make_current(clip.clone());

        let mut actions = Vec::new();
        for (&to, peer) in &mut self.peers {
            peer.queue(clip.clone());
            if peer.connected {
                actions.push(Action::Send {
                    to,
                    clip: clip.clone(),
                });
            }
        }
        actions
    }

    /// A clip arrived. The caller works out `clip.copied_at` from its age, and acknowledges it
    /// whatever happens here.
    pub fn received(&mut self, now: Time, clip: Clip) -> Vec<Action> {
        if !self.peers.contains_key(&clip.origin)
            || !fits(&clip.body)
            || !self.seen.insert(clip.origin, clip.id)
        {
            return Vec::new();
        }
        self.highest_order = self.highest_order.max(clip.order);
        let clip = Arc::new(clip);
        let wins = self.beats_current(&clip);
        let fresh = now.since(clip.copied_at) < FRESH;
        self.remember(clip.clone());
        if !wins || !fresh {
            return Vec::new();
        }

        let unchanged = self
            .current
            .as_ref()
            .and_then(|current| current.clip.as_ref())
            .is_some_and(|current| current.body == clip.body);
        self.make_current(clip.clone());
        // Writing what is already there would only create an echo.
        if unchanged {
            return Vec::new();
        }
        self.last_write = Some((clip.body.clone(), now));
        vec![Action::WriteClipboard(clip.body.clone())]
    }

    /// A laptop connected, or moved to a new connection. Sends what it has not acknowledged,
    /// newest first, so that its clipboard changes at most once.
    pub fn connected(&mut self, id: LaptopId) -> Vec<Action> {
        let Some(peer) = self.peers.get_mut(&id) else {
            return Vec::new();
        };
        peer.connected = true;
        peer.outbox
            .iter()
            .rev()
            .map(|clip| Action::Send {
                to: id,
                clip: clip.clone(),
            })
            .collect()
    }

    pub fn disconnected(&mut self, id: LaptopId) {
        if let Some(peer) = self.peers.get_mut(&id) {
            peer.connected = false;
            peer.trim();
        }
    }

    pub fn acknowledged(&mut self, from: LaptopId, clip: ClipId) {
        if let Some(peer) = self.peers.get_mut(&from) {
            peer.outbox.retain(|waiting| waiting.id != clip);
        }
    }

    /// Our own write, reported back by the OS or copied again by another clipboard tool.
    fn is_echo(&self, now: Time, body: &Body) -> bool {
        self.last_write
            .as_ref()
            .is_some_and(|(written, at)| written == body && now.since(*at) < ECHO)
            && self
                .current
                .as_ref()
                .and_then(|current| current.clip.as_ref())
                .is_some_and(|current| current.body == *body)
    }

    fn beats_current(&self, clip: &Clip) -> bool {
        let Some(current) = &self.current else {
            return true;
        };
        let Some(known) = &current.clip else {
            return clip.copied_at > current.copied_at;
        };
        newer(clip, known)
    }

    fn make_current(&mut self, clip: Arc<Clip>) {
        self.current = Some(Current {
            copied_at: clip.copied_at,
            clip: Some(clip),
        });
    }

    fn remember(&mut self, clip: Arc<Clip>) {
        if let Some(index) = self.history.iter().position(|old| old.body == clip.body) {
            if !newer(&clip, &self.history[index]) {
                return;
            }
            self.history.remove(index);
        }
        let index = self
            .history
            .iter()
            .position(|old| newer(&clip, old))
            .unwrap_or(self.history.len());
        self.history.insert(index, clip);
        self.history.truncate(HISTORY_LIMIT);
    }
}

impl Peer {
    fn queue(&mut self, clip: Arc<Clip>) {
        // The newer copy stands in for an older one with the same content, which would
        // otherwise use up one of the few places kept for a laptop that is offline.
        self.outbox.retain(|waiting| waiting.body != clip.body);
        self.outbox.push_back(clip);
        self.trim();
    }

    fn trim(&mut self) {
        let limit = if self.connected {
            IN_FLIGHT_LIMIT
        } else {
            OFFLINE_LIMIT
        };
        let excess = self.outbox.len().saturating_sub(limit);
        self.outbox.drain(..excess);
    }
}

fn fits(body: &Body) -> bool {
    match body {
        Body::Text(text) => !text.is_empty() && text.len() <= MAX_TEXT_BYTES,
    }
}

/// Whether `a` was copied after `b`. Both laptops reach the same answer for the same two clips.
fn newer(a: &Clip, b: &Clip) -> bool {
    if a.origin == b.origin && a.id.session == b.id.session {
        return a.id.number > b.id.number;
    }
    let apart = a.copied_at.0.abs_diff(b.copied_at.0);
    if apart <= SIMULTANEOUS && a.origin != b.origin {
        return (a.order, a.origin) > (b.order, b.origin);
    }
    a.copied_at > b.copied_at
}

/// Clips already handled, forgetting the oldest beyond a limit.
#[derive(Default)]
struct Seen {
    order: VecDeque<(LaptopId, ClipId)>,
    known: HashSet<(LaptopId, ClipId)>,
}

impl Seen {
    /// Returns false if the clip was already here.
    fn insert(&mut self, origin: LaptopId, id: ClipId) -> bool {
        if !self.known.insert((origin, id)) {
            return false;
        }
        self.order.push_back((origin, id));
        if self.order.len() > SEEN_LIMIT
            && let Some(oldest) = self.order.pop_front()
        {
            self.known.remove(&oldest);
        }
        true
    }
}

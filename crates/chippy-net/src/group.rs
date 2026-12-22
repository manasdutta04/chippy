//! The task that owns all sync state. Everything else sends it messages.

use std::{collections::BTreeMap, net::IpAddr, sync::Arc, time::Duration};

use chippy_core::{Action, Body, Clip, ClipKey, Engine, LocalChange, Time};
use iroh::{Endpoint, EndpointId, Watcher, endpoint::Connection};
use n0_future::StreamExt;
use tokio::{
    sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot},
    task::AbortHandle,
    time::{MissedTickBehavior, interval, timeout},
};

use crate::{
    clock,
    code::{CodeOffer, Refusal},
    lan::{Lan, Sighting},
    link::{self, Greeted, Link, LinkEvent},
    node::{NodeEvent, Peer, PeerStatus, Reach, laptop},
    pairing::{self, Claim, Offer, Request, Ticket},
    wire::clean_name,
};

const TICK: Duration = Duration::from_secs(2);
/// A gap this long between ticks means the laptop was asleep.
const ASLEEP: Duration = Duration::from_secs(10);
/// First attempts are short, because the network may only just be coming back.
const DIAL_LIMITS: [Duration; 3] = [
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(15),
];
/// How long to call it connecting before saying that the other laptop is offline.
const HOPEFUL: Duration = Duration::from_secs(10);
const LONGEST_PAUSE: Duration = Duration::from_secs(30);
const MAX_LINKS: usize = 4;
/// Strangers can open connections, so only this many may be unidentified at once.
const MAX_UNIDENTIFIED: usize = 32;
const HANDSHAKE: Duration = Duration::from_secs(15);
/// Anyone on the network can announce any number of laptops.
const MAX_NEARBY: usize = 20;

pub enum Control {
    Clipboard(LocalChange),
    RemoveClip(ClipKey),
    UndoRemove,
    ClearHistory,
    Rename(Arc<str>),
    Offer(Offer),
    ShowCode(CodeOffer),
    HideCode,
    Paired(Peer),
    Remove(EndpointId),
    Pause(bool),
    Close(oneshot::Sender<()>),
}

enum Input {
    Knock(Connection, OwnedSemaphorePermit),
    PairRequest(Request),
    Greeted(Greeted),
    DialFailed {
        id: EndpointId,
        attempt: u64,
    },
    Link {
        id: EndpointId,
        number: usize,
        event: LinkEvent,
    },
    AddressChanged,
}

pub struct Group {
    endpoint: Endpoint,
    name: Arc<str>,
    engine: Engine,
    members: BTreeMap<EndpointId, Member>,
    /// No connections are made or accepted, except to pair.
    paused: bool,
    offer: Option<Offer>,
    code: Option<CodeOffer>,
    /// Laptops on this network that are showing a code.
    nearby: BTreeMap<EndpointId, String>,
    local_changes: u64,
    attempts: u64,
    lan: Option<Lan>,
    reported: Option<Vec<PeerStatus>>,
    reported_history: Vec<ClipKey>,
    reported_nearby: Vec<Peer>,
    events: mpsc::UnboundedSender<NodeEvent>,
    inputs: mpsc::Sender<Input>,
    input: mpsc::Receiver<Input>,
}

struct Member {
    name: String,
    /// Usually one. Both laptops may connect at the same moment, and then there are two until
    /// the laptop with the lower ID closes one. The last is used for sending.
    links: Vec<Link>,
    dial: Option<Dial>,
    dial_at: Time,
    failures: u32,
    /// When there was last a reason to expect a connection.
    hopeful_since: Time,
}

struct Dial {
    attempt: u64,
    task: AbortHandle,
}

impl Drop for Dial {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Member {
    fn dial_soon(&mut self) {
        self.failures = 0;
        self.dial_at = clock::now();
        self.hopeful_since = self.dial_at;
        self.dial = None;
    }
}

impl Group {
    pub fn new(
        endpoint: Endpoint,
        name: Arc<str>,
        peers: Vec<Peer>,
        paused: bool,
        lan: Option<Lan>,
        events: mpsc::UnboundedSender<NodeEvent>,
    ) -> Self {
        let (inputs, input) = mpsc::channel(64);
        let mut group = Group {
            engine: Engine::new(laptop(endpoint.id()), rand::random()),
            endpoint,
            name,
            members: BTreeMap::new(),
            paused,
            offer: None,
            code: None,
            nearby: BTreeMap::new(),
            local_changes: 0,
            attempts: 0,
            lan,
            reported: None,
            reported_history: Vec::new(),
            reported_nearby: Vec::new(),
            events,
            inputs,
            input,
        };
        for peer in peers {
            group.add(peer);
        }
        group
    }

    pub async fn run(
        mut self,
        mut controls: mpsc::UnboundedReceiver<Control>,
        mut found: mpsc::Receiver<Sighting>,
    ) {
        let watcher = tokio::spawn(watch_addresses(self.endpoint.clone(), self.inputs.clone()));
        let unidentified = Arc::new(Semaphore::new(MAX_UNIDENTIFIED));
        let mut ticks = interval(TICK);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut last_tick = clock::now();
        let mut done = None;

        loop {
            self.dial_missing();
            self.report();
            tokio::select! {
                control = controls.recv() => match control {
                    Some(Control::Close(reply)) => {
                        done = Some(reply);
                        break;
                    }
                    Some(control) => self.control(control),
                    None => break,
                },
                Some(input) = self.input.recv() => self.input(input),
                Some(sighting) = found.recv() => self.found(sighting),
                Some(incoming) = self.endpoint.accept() => {
                    let Ok(permit) = unidentified.clone().try_acquire_owned() else {
                        incoming.refuse();
                        continue;
                    };
                    let inputs = self.inputs.clone();
                    tokio::spawn(async move {
                        if let Ok(Ok(connection)) = timeout(HANDSHAKE, incoming).await {
                            let _ = inputs.send(Input::Knock(connection, permit)).await;
                        }
                    });
                }
                _ = ticks.tick() => {
                    let now = clock::now();
                    if now.since(last_tick) > ASLEEP {
                        self.woke_up();
                    }
                    last_tick = now;
                    self.engine.forget_removed(now);
                    if self.code.as_ref().is_some_and(|offer| offer.has_expired(now)) {
                        self.show_code(None);
                    }
                }
            }
        }

        watcher.abort();
        if let Some(lan) = &self.lan {
            lan.stop();
        }
        self.members.clear();
        self.endpoint.close().await;
        if let Some(done) = done {
            let _ = done.send(());
        }
    }

    fn control(&mut self, control: Control) {
        match control {
            Control::Clipboard(change) => {
                self.local_changes += 1;
                let change = match change {
                    // A ticket would let whoever sees it pair, so it goes nowhere.
                    LocalChange::Copied(Body::Text(text)) if Ticket::is_ticket(&text) => {
                        LocalChange::Other
                    }
                    change => change,
                };
                let actions = self.engine.local_change(clock::now(), change);
                self.act(actions);
            }
            Control::RemoveClip(clip) => self.engine.remove_clip(clock::now(), clip),
            Control::UndoRemove => {
                let actions = self.engine.undo_remove(clock::now());
                self.act(actions);
            }
            Control::ClearHistory => self.engine.clear_history(),
            Control::Rename(name) => {
                self.name = name;
                if self.code.is_some()
                    && let Some(lan) = &self.lan
                {
                    lan.announce_name(Some(&*self.name));
                }
                // Laptops say their name when they connect, so connect again.
                self.hang_up();
            }
            Control::Offer(offer) => self.offer = Some(offer),
            Control::ShowCode(offer) => self.show_code(Some(offer)),
            Control::HideCode => self.show_code(None),
            Control::Paired(peer) => self.paired(peer),
            Control::Remove(id) => {
                self.engine.remove_peer(laptop(id));
                // Dropping the links closes them.
                self.members.remove(&id);
            }
            Control::Pause(paused) if paused == self.paused => {}
            Control::Pause(paused) => {
                tracing::info!(paused, "sync paused or resumed");
                self.paused = paused;
                self.hang_up();
            }
            // The loop deals with this one.
            Control::Close(_) => {}
        }
    }

    fn input(&mut self, input: Input) {
        match input {
            Input::Knock(connection, permit) => self.knock(connection, permit),
            Input::PairRequest(request) => self.pair(request),
            Input::Greeted(greeted) => self.link_up(greeted),
            Input::DialFailed { id, attempt } => {
                if let Some(member) = self.members.get_mut(&id)
                    && member
                        .dial
                        .as_ref()
                        .is_some_and(|dial| dial.attempt == attempt)
                {
                    member.dial = None;
                    member.failures += 1;
                    member.dial_at = Time(clock::now().0 + pause_after(member.failures));
                }
            }
            Input::Link { id, number, event } => self.link_event(id, number, event),
            Input::AddressChanged => {
                tracing::info!("the network changed");
                self.look_again();
                for member in self.members.values_mut() {
                    member.dial_soon();
                }
            }
        }
    }

    /// Someone connected and proved which key they hold.
    fn knock(&mut self, connection: Connection, permit: OwnedSemaphorePermit) {
        let inputs = self.inputs.clone();
        if connection.alpn() == pairing::ALPN && (self.offer.is_some() || self.code.is_some()) {
            let me = self.endpoint.id();
            let code = self.code.as_ref().map(|offer| offer.code.clone());
            tokio::spawn(async move {
                if let Some(request) = pairing::read_request(&connection, me, code).await {
                    let _ = inputs.send(Input::PairRequest(request)).await;
                }
                drop(permit);
            });
        } else if connection.alpn() == link::ALPN
            && self.members.contains_key(&connection.remote_id())
            && !self.paused
        {
            let name = self.name.clone();
            tokio::spawn(async move {
                if let Some(greeted) = link::answer(connection, &name).await {
                    let _ = inputs.send(Input::Greeted(greeted)).await;
                }
                drop(permit);
            });
        } else {
            connection.close(1u32.into(), b"not now");
        }
    }

    fn pair(&mut self, request: Request) {
        let now = clock::now();
        let verdict = match &request.claim {
            Claim::Ticket(secret) => match &self.offer {
                Some(offer) if offer.accepts(secret, now) => Ok(()),
                _ => Err(Refusal::Expired),
            },
            // Judged here, one at a time, so tries made at the same moment all count.
            Claim::Code { code, matches, .. } => match &mut self.code {
                Some(offer) => offer.judge(code, *matches, now),
                None => Err(Refusal::Expired),
            },
        };
        if let Err(why) = verdict {
            tracing::info!(?why, "refused to pair");
            if why == Refusal::Locked {
                self.show_code(None);
                let _ = self.events.send(NodeEvent::CodeLocked);
            }
            request.refuse(why);
            return;
        }
        self.paired(request.peer.clone());
        let name = self.name.clone();
        tokio::spawn(async move { request.accept(&name).await });
    }

    fn paired(&mut self, peer: Peer) {
        tracing::info!("paired");
        self.offer = None;
        self.show_code(None);
        self.add(peer.clone());
        let _ = self.events.send(NodeEvent::Paired(peer));
    }

    fn show_code(&mut self, offer: Option<CodeOffer>) {
        self.code = offer;
        if let Some(lan) = &self.lan {
            lan.announce_name(self.code.is_some().then_some(&*self.name));
        }
    }

    fn add(&mut self, peer: Peer) {
        if peer.id == self.endpoint.id() {
            return;
        }
        self.engine.add_peer(laptop(peer.id));
        let member = self.members.entry(peer.id).or_insert_with(|| Member {
            name: String::new(),
            links: Vec::new(),
            dial: None,
            dial_at: clock::now(),
            failures: 0,
            hopeful_since: clock::now(),
        });
        member.name = clean_name(&peer.name);
        member.dial_soon();
    }

    /// Starts looking for laptops afresh. What was found on another network is no use here.
    fn look_again(&mut self) {
        self.nearby.clear();
        if let Some(lan) = &self.lan {
            lan.restart();
        }
    }

    /// Something was heard about a laptop on this network.
    fn found(&mut self, sighting: Sighting) {
        let id = match sighting {
            Sighting::Seen { id, name } => {
                match name {
                    Some(name)
                        if self.nearby.len() < MAX_NEARBY || self.nearby.contains_key(&id) =>
                    {
                        self.nearby.insert(id, clean_name(&name));
                    }
                    Some(_) => {}
                    None => {
                        self.nearby.remove(&id);
                    }
                }
                id
            }
            Sighting::Gone(id) => {
                self.nearby.remove(&id);
                return;
            }
        };
        if let Some(member) = self.members.get_mut(&id)
            && member.links.is_empty()
            && member.dial.is_none()
        {
            member.dial_soon();
        }
    }

    fn link_up(&mut self, greeted: Greeted) {
        let id = greeted.connection.remote_id();
        // It may have been removed, or sync paused, while it was saying hello.
        let Some(member) = self.members.get_mut(&id).filter(|_| !self.paused) else {
            greeted.connection.close(1u32.into(), b"not now");
            return;
        };
        tracing::info!("connected");
        member.name.clone_from(&greeted.name);
        member.failures = 0;
        member.dial = None;

        let inputs = self.inputs.clone();
        let link = Link::start(greeted, move |number, event| {
            let inputs = inputs.clone();
            async move {
                let _ = inputs.send(Input::Link { id, number, event }).await;
            }
        });
        // Only one side may choose, or each could close the link the other kept.
        if self.endpoint.id() < id {
            member.links.clear();
        } else if member.links.len() >= MAX_LINKS {
            member.links.remove(0);
        }
        member.links.push(link);
        let actions = self.engine.connected(laptop(id));
        self.act(actions);
    }

    fn link_event(&mut self, id: EndpointId, number: usize, event: LinkEvent) {
        let Some(member) = self.members.get_mut(&id) else {
            return;
        };
        let Some(index) = member.links.iter().position(|link| link.number == number) else {
            return;
        };
        match event {
            LinkEvent::Clip {
                id: clip,
                copied_at,
                order,
                body,
            } => {
                member.links[index].acknowledge(clip);
                let Some(body) = body else {
                    return;
                };
                let clip = Clip {
                    id: clip,
                    origin: laptop(id),
                    copied_at,
                    order,
                    body,
                };
                let now = clock::now();
                let delay = now.since(copied_at);
                tracing::info!(?delay, "received a clip");
                let actions = self.engine.received(now, clip);
                self.act(actions);
            }
            LinkEvent::Ack(clip) => self.engine.acknowledged(laptop(id), clip),
            LinkEvent::Closed => {
                let was_sending = index + 1 == member.links.len();
                member.links.remove(index);
                if member.links.is_empty() {
                    tracing::info!("disconnected");
                    member.dial_soon();
                    self.engine.disconnected(laptop(id));
                } else if was_sending {
                    // Whatever that link did not deliver goes out on the one that is left.
                    let actions = self.engine.connected(laptop(id));
                    self.act(actions);
                }
            }
        }
    }

    fn woke_up(&mut self) {
        tracing::info!("woke up, reconnecting");
        // The other laptops gave up on these connections while this one slept.
        self.hang_up();
        self.look_again();
        let endpoint = self.endpoint.clone();
        tokio::spawn(async move { endpoint.network_change().await });
    }

    /// Closes every connection, to start again as soon as that is allowed.
    fn hang_up(&mut self) {
        for (id, member) in &mut self.members {
            member.links.clear();
            member.dial_soon();
            self.engine.disconnected(laptop(*id));
        }
    }

    fn dial_missing(&mut self) {
        if self.paused {
            return;
        }
        let now = clock::now();
        for (&id, member) in &mut self.members {
            if !member.links.is_empty() || member.dial.is_some() || now < member.dial_at {
                continue;
            }
            self.attempts += 1;
            let attempt = self.attempts;
            let step = usize::try_from(member.failures).unwrap_or(usize::MAX);
            let limit = DIAL_LIMITS[step.min(DIAL_LIMITS.len() - 1)];
            let (endpoint, name) = (self.endpoint.clone(), self.name.clone());
            let inputs = self.inputs.clone();
            let task = tokio::spawn(async move {
                let input = match link::dial(&endpoint, id, &name, limit).await {
                    Some(greeted) => Input::Greeted(greeted),
                    None => Input::DialFailed { id, attempt },
                };
                let _ = inputs.send(input).await;
            });
            member.dial = Some(Dial {
                attempt,
                task: task.abort_handle(),
            });
        }
    }

    fn act(&self, actions: Vec<Action>) {
        for action in actions {
            match action {
                Action::Send { to, clip } => {
                    let link = EndpointId::from_bytes(&to.0)
                        .ok()
                        .and_then(|id| self.members.get(&id)?.links.last());
                    if let Some(link) = link {
                        link.send(clip);
                    }
                }
                Action::WriteClipboard(body) => {
                    let _ = self.events.send(NodeEvent::Write {
                        body,
                        after: self.local_changes,
                    });
                }
            }
        }
    }

    fn report(&mut self) {
        let history = self.engine.history();
        if !history
            .iter()
            .map(|clip| clip.key())
            .eq(self.reported_history.iter().copied())
        {
            self.reported_history = history.iter().map(|clip| clip.key()).collect();
            let _ = self.events.send(NodeEvent::History(history.to_vec()));
        }
        let now = clock::now();
        let status = self
            .members
            .iter()
            .map(|(&id, member)| PeerStatus {
                peer: Peer {
                    id,
                    name: member.name.clone(),
                },
                reach: match member.links.last() {
                    None if !self.paused && now.since(member.hopeful_since) < HOPEFUL => {
                        Reach::Connecting
                    }
                    None => Reach::Offline,
                    Some(link) if link.is_relayed() => Reach::Relayed,
                    Some(_) => Reach::Direct,
                },
            })
            .collect();
        if self.reported.as_ref() != Some(&status) {
            self.reported = Some(status.clone());
            let _ = self.events.send(NodeEvent::Peers(status));
        }
        // A laptop that is already connected needs no pairing. One that is paired but not
        // connected might, because it may have removed this one.
        let is_connected =
            |id| matches!(self.members.get(id), Some(member) if !member.links.is_empty());
        let nearby: Vec<Peer> = self
            .nearby
            .iter()
            .filter(|(id, _)| !is_connected(*id))
            .map(|(&id, name)| Peer {
                id,
                name: name.clone(),
            })
            .collect();
        if self.reported_nearby != nearby {
            self.reported_nearby.clone_from(&nearby);
            let _ = self.events.send(NodeEvent::Nearby(nearby));
        }
    }
}

fn pause_after(failures: u32) -> Duration {
    let doubled = 2u64.saturating_pow(failures.saturating_sub(1).min(8));
    Duration::from_secs(doubled).min(LONGEST_PAUSE)
}

/// Reports when this laptop's own IP addresses change, which means another network.
async fn watch_addresses(endpoint: Endpoint, inputs: mpsc::Sender<Input>) {
    // Public IPv4 addresses are left out. They belong to the router and come and go as iroh
    // learns about them.
    let is_own = |ip: &IpAddr| match ip {
        IpAddr::V4(ip) => ip.is_private() || ip.is_link_local(),
        IpAddr::V6(_) => true,
    };
    let mut changes = endpoint.watch_addr().stream();
    let mut known = None;
    while let Some(addr) = changes.next().await {
        let mut ips: Vec<_> = addr.ip_addrs().map(|addr| addr.ip()).collect();
        ips.retain(is_own);
        ips.sort_unstable();
        ips.dedup();
        let changed = known.as_ref().is_some_and(|known| *known != ips);
        known = Some(ips);
        if changed && inputs.send(Input::AddressChanged).await.is_err() {
            return;
        }
    }
}

//! This laptop's place in the group: who it is paired with, and what to do about each clip.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use chippy_core::{Body, Clip, ClipKey, LaptopId, LocalChange};
use iroh::{
    Endpoint, EndpointAddr, EndpointId, SecretKey,
    address_lookup::memory::MemoryLookup,
    endpoint::{PortmapperConfig, QuicTransportConfig, presets},
};
use serde::{Deserialize, Serialize};
use tokio::{
    sync::{mpsc, oneshot},
    time::timeout,
};

use crate::{
    code::{Code, CodeOffer},
    group::{Control, Group},
    lan::Lan,
    link,
    pairing::{self, Offer, PairError, Ticket},
    wire::clean_name,
};

/// A connection with no sign of life for this long is dropped.
const SILENCE: Duration = Duration::from_secs(15);
const KEEP_ALIVE: Duration = Duration::from_secs(5);
/// How long a new ticket waits until this laptop can be found from other networks.
const ONLINE: Duration = Duration::from_secs(5);

/// A paired laptop.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peer {
    pub id: EndpointId,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Offline,
    /// Not connected for a few seconds only, and trying.
    Connecting,
    Direct,
    Relayed,
}

impl Reach {
    pub fn is_connected(self) -> bool {
        matches!(self, Reach::Direct | Reach::Relayed)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerStatus {
    pub peer: Peer,
    pub reach: Reach,
}

#[derive(Clone, Debug)]
pub enum NodeEvent {
    /// Put this on the clipboard, unless something was copied here since. `after` is how many
    /// calls to [`Node::clipboard_changed`] had been dealt with when this was decided.
    Write { body: Body, after: u64 },
    /// The recent clips changed. Newest first.
    History(Vec<Arc<Clip>>),
    /// The paired laptops, or how they are reached, changed.
    Peers(Vec<PeerStatus>),
    /// The laptops on this network that are showing a pairing code. Anyone can claim any name.
    Nearby(Vec<Peer>),
    /// Pairing finished, whichever laptop started it. No code or ticket works any more.
    Paired(Peer),
    /// The code this laptop was showing was typed wrong too often and has stopped working.
    CodeLocked,
}

pub enum Network {
    /// Local discovery, plus the public address service and relays run by the iroh team.
    Everywhere,
    /// This computer only, with addresses from a shared table. For tests.
    Loopback(MemoryLookup),
}

pub struct Config {
    pub secret_key: SecretKey,
    pub name: String,
    pub peers: Vec<Peer>,
    /// Whether to start as after [`Node::set_paused`].
    pub paused: bool,
    pub network: Network,
}

#[derive(Debug, thiserror::Error)]
#[error("could not start networking: {0}")]
pub struct StartError(String);

/// A running laptop. Syncing stops when the last copy of this is dropped.
#[derive(Clone)]
pub struct Node {
    endpoint: Endpoint,
    name: Arc<Mutex<Arc<str>>>,
    control: mpsc::UnboundedSender<Control>,
}

impl Node {
    pub async fn start(
        config: Config,
    ) -> Result<(Self, mpsc::UnboundedReceiver<NodeEvent>), StartError> {
        let transport = QuicTransportConfig::builder()
            .max_idle_timeout(Some(SILENCE.try_into().map_err(failed)?))
            .keep_alive_interval(KEEP_ALIVE)
            .build();
        let (builder, everywhere) = match config.network {
            Network::Everywhere => (Endpoint::builder(presets::N0), true),
            Network::Loopback(table) => {
                let builder = Endpoint::builder(presets::Minimal)
                    .relay_mode(iroh::RelayMode::Disabled)
                    .clear_ip_transports()
                    .bind_addr("127.0.0.1:0")
                    .map_err(failed)?
                    .address_lookup(table);
                (builder, false)
            }
        };
        let endpoint = builder
            .secret_key(config.secret_key)
            .alpns(vec![link::ALPN.to_vec(), pairing::ALPN.to_vec()])
            .transport_config(transport)
            // By default iroh asks the router to open a port. Nobody agreed to that.
            .portmapper_config(PortmapperConfig::Disabled)
            .bind()
            .await
            .map_err(failed)?;

        let (found_sender, found) = mpsc::channel(32);
        let lan = if everywhere {
            let lan = Lan::new(endpoint.id(), found_sender);
            endpoint.address_lookup().map_err(failed)?.add(lan.clone());
            Some(lan)
        } else {
            None
        };

        let name: Arc<str> = clean_name(&config.name).into();
        let (control, controls) = mpsc::unbounded_channel();
        let (events, receiver) = mpsc::unbounded_channel();
        let group = Group::new(
            endpoint.clone(),
            name.clone(),
            config.peers,
            config.paused,
            lan,
            events,
        );
        tokio::spawn(group.run(controls, found));
        let node = Node {
            endpoint,
            name: Arc::new(Mutex::new(name)),
            control,
        };
        Ok((node, receiver))
    }

    pub fn id(&self) -> EndpointId {
        self.endpoint.id()
    }

    /// Where this laptop can be reached right now.
    pub fn addr(&self) -> EndpointAddr {
        self.endpoint.addr()
    }

    /// Call for every change on this laptop's clipboard, in order.
    pub fn clipboard_changed(&self, change: LocalChange) {
        self.tell(Control::Clipboard(change));
    }

    /// Takes a clip out of the history of this laptop, and stops it from going to laptops that
    /// have not received it yet.
    pub fn remove_clip(&self, clip: ClipKey) {
        self.tell(Control::RemoveClip(clip));
    }

    /// Brings back the clip that was removed last, if that was only seconds ago.
    pub fn undo_remove(&self) {
        self.tell(Control::UndoRemove);
    }

    /// Makes a ticket that pairs one laptop. Any earlier ticket stops working.
    pub async fn offer(&self) -> Result<Ticket, PairError> {
        // Without this the ticket would only work on the same network. With no internet it
        // never happens, and the same network is all there is.
        let _ = timeout(ONLINE, self.endpoint.online()).await;
        let (offer, ticket) = Offer::new(self.endpoint.id());
        self.control
            .send(Control::Offer(offer))
            .map_err(|_| PairError::Stopped)?;
        Ok(ticket)
    }

    /// Pairs with the laptop that made this ticket.
    pub async fn join(&self, ticket: &Ticket) -> Result<Peer, PairError> {
        if ticket.id == self.endpoint.id() {
            return Err(PairError::OwnTicket);
        }
        let peer = pairing::join(&self.endpoint, ticket, &self.name()).await?;
        self.control
            .send(Control::Paired(peer.clone()))
            .map_err(|_| PairError::Stopped)?;
        Ok(peer)
    }

    /// Makes a code that pairs one laptop on this network, for [`crate::CODE_LIFETIME`]. Any
    /// earlier code stops working. This laptop's name is announced on the network until then.
    pub fn show_code(&self) -> Code {
        let code = Code::generate();
        self.tell(Control::ShowCode(CodeOffer::new(code.clone())));
        code
    }

    /// Makes the code stop working.
    pub fn hide_code(&self) {
        self.tell(Control::HideCode);
    }

    /// Pairs with a nearby laptop using the code it shows.
    pub async fn join_with_code(&self, id: EndpointId, code: &Code) -> Result<Peer, PairError> {
        let peer = pairing::join_with_code(&self.endpoint, id, code, &self.name()).await?;
        self.control
            .send(Control::Paired(peer.clone()))
            .map_err(|_| PairError::Stopped)?;
        Ok(peer)
    }

    /// Empties the list of recent clips on this laptop.
    pub fn clear_history(&self) {
        self.tell(Control::ClearHistory);
    }

    /// Changes what this laptop is called. The paired laptops learn it by connecting again,
    /// which they do at once.
    pub fn rename(&self, name: &str) {
        let name: Arc<str> = clean_name(name).into();
        *self.name.lock().unwrap_or_else(PoisonError::into_inner) = name.clone();
        self.tell(Control::Rename(name));
    }

    fn name(&self) -> Arc<str> {
        self.name
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Unpairs a laptop and closes its connection.
    pub fn remove(&self, id: EndpointId) {
        self.tell(Control::Remove(id));
    }

    /// While paused this laptop is not connected to any other, so to them it looks switched
    /// off and they keep their clips for later. Pairing still works.
    pub fn set_paused(&self, paused: bool) {
        self.tell(Control::Pause(paused));
    }

    /// Closes every connection and stops.
    pub async fn close(&self) {
        let (done, closed) = oneshot::channel();
        self.tell(Control::Close(done));
        let _ = closed.await;
    }

    fn tell(&self, control: Control) {
        // Fails only after closing, when there is nothing left to do.
        let _ = self.control.send(control);
    }
}

pub fn laptop(id: EndpointId) -> LaptopId {
    LaptopId(*id.as_bytes())
}

fn failed(error: impl std::fmt::Display) -> StartError {
    StartError(error.to_string())
}

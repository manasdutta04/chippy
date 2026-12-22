//! Joins this laptop's clipboard to the paired laptops.
//!
//! Kept apart from the app shell so it can be tested without one.

use std::{sync::Arc, thread, time::Duration};

use chippy_clipboard::{Clipboard, Event, Sharing};
use chippy_core::Body;
use chippy_net::{Code, Config, EndpointId, Node, NodeEvent, PairError, Peer, PeerStatus, Ticket};

/// The clipboard already retries for a quarter of a second each time.
const WRITE_ATTEMPTS: u32 = 4;
const WRITE_PAUSE: Duration = Duration::from_millis(250);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Clipboard(#[from] chippy_clipboard::Error),
    #[error(transparent)]
    Network(#[from] chippy_net::StartError),
    #[error(transparent)]
    Pair(#[from] PairError),
    #[error("could not start a thread: {0}")]
    Thread(std::io::Error),
}

#[derive(Clone, Debug)]
pub enum Status {
    /// The paired laptops, or how they are reached, changed.
    Peers(Vec<PeerStatus>),
    /// The laptops on this network that are showing a pairing code.
    Nearby(Vec<Peer>),
    /// Pairing finished, whichever laptop started it.
    Paired(Peer),
    /// The code this laptop was showing was typed wrong too often.
    CodeLocked,
    /// The system started or stopped refusing clipboard access.
    ClipboardBlocked(bool),
}

/// Keeps the clipboard in sync until [`Sync::close`].
#[derive(Clone)]
pub struct Sync {
    node: Node,
    clipboard: Arc<Clipboard>,
}

impl Sync {
    /// `on_status` runs on background threads and should return quickly.
    pub async fn start(
        config: Config,
        on_status: impl Fn(Status) + Send + std::marker::Sync + 'static,
    ) -> Result<Self, Error> {
        let (node, mut events) = Node::start(config).await?;
        let on_status = Arc::new(on_status);

        let (reporter, status) = (node.clone(), on_status.clone());
        let clipboard = Arc::new(Clipboard::watch(move |event| match event {
            Event::Changed(change) => reporter.clipboard_changed(change),
            Event::Blocked(blocked) => status(Status::ClipboardBlocked(blocked)),
        })?);

        let writer = clipboard.clone();
        // Clipboard writes block, so they get a thread. It ends when the node closes.
        thread::Builder::new()
            .name("received clips".into())
            .spawn(move || {
                while let Some(event) = events.blocking_recv() {
                    match event {
                        NodeEvent::Write { body, after } => write(&writer, &body, after),
                        NodeEvent::Peers(peers) => on_status(Status::Peers(peers)),
                        NodeEvent::Nearby(peers) => on_status(Status::Nearby(peers)),
                        NodeEvent::Paired(peer) => on_status(Status::Paired(peer)),
                        NodeEvent::CodeLocked => on_status(Status::CodeLocked),
                    }
                }
            })
            .map_err(Error::Thread)?;
        Ok(Sync { node, clipboard })
    }

    /// Puts a new pairing ticket on the clipboard, for this laptop's user to pass on.
    pub async fn copy_ticket(&self) -> Result<(), Error> {
        let ticket = self.node.offer().await?;
        self.clipboard.write(ticket.to_string(), Sharing::Private)?;
        Ok(())
    }

    pub async fn join_with_ticket(&self, ticket: &str) -> Result<Peer, Error> {
        let ticket: Ticket = ticket.parse()?;
        Ok(self.node.join(&ticket).await?)
    }

    /// Makes a code that pairs one laptop on this network. Any earlier code stops working.
    pub fn show_code(&self) -> Code {
        self.node.show_code()
    }

    /// Makes the code stop working.
    pub fn hide_code(&self) {
        self.node.hide_code();
    }

    pub async fn join_with_code(&self, id: EndpointId, code: &Code) -> Result<Peer, PairError> {
        self.node.join_with_code(id, code).await
    }

    pub fn remove(&self, id: EndpointId) {
        self.node.remove(id);
    }

    pub async fn close(&self) {
        self.node.close().await;
    }
}

fn write(clipboard: &Clipboard, body: &Body, after: u64) {
    let Body::Text(text) = body;
    for _ in 0..WRITE_ATTEMPTS {
        match clipboard.write_received(text.to_string(), after) {
            Ok(true) => return,
            Ok(false) => {
                tracing::info!("kept a newer local copy");
                return;
            }
            Err(error) => tracing::warn!(%error, "could not write a received clip"),
        }
        thread::sleep(WRITE_PAUSE);
    }
}

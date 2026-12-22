//! Joins this laptop's clipboard to the paired laptops.
//!
//! Kept apart from the app shell so it can be tested without one.

use std::{sync::Arc, thread, time::Duration};

use chippy_clipboard::{Clipboard, Event, Sharing};
use chippy_core::Body;
use chippy_net::{Config, EndpointId, Node, NodeEvent, PairError, Peer, PeerStatus, Ticket};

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

    /// Pairs using the ticket on the clipboard.
    pub async fn pair_with_copied_ticket(&self) -> Result<Peer, Error> {
        let text = self.clipboard.read()?.ok_or(PairError::NotATicket)?;
        let ticket: Ticket = text.parse()?;
        Ok(self.node.join(&ticket).await?)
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

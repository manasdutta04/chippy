//! Joins this laptop's clipboard to the paired laptops.
//!
//! Kept apart from the app shell so it can be tested without one.

use std::{sync::Arc, thread, time::Duration};

pub use chippy_clipboard::open_apps;
use chippy_clipboard::{Clipboard, Event, Sharing};
pub use chippy_core::{App, Rules, clean_name};
use chippy_core::{Body, Clip, ClipKey, LocalChange};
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
    /// The recent clips changed. Newest first.
    History(Vec<Arc<Clip>>),
    /// The paired laptops, or how they are reached, changed.
    Peers(Vec<PeerStatus>),
    /// The laptops on this network that are showing a pairing code.
    Nearby(Vec<Peer>),
    /// Pairing finished, whichever laptop started it.
    Paired(Peer),
    /// The code this laptop was showing was typed wrong too often.
    CodeLocked,
    /// Something was copied on this laptop, whether or not Chippy recorded it.
    Copied {
        /// The app it most likely came from, if that is known.
        from: Option<App>,
        too_large: bool,
    },
    /// A clip from another laptop was put on the clipboard.
    Received,
    /// A recent clip was put on the clipboard again.
    Chosen,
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
    /// `on_status` runs on background threads and should return quickly. Whether to start
    /// paused is up to `rules`, not `config`.
    pub async fn start(
        mut config: Config,
        rules: Rules,
        on_status: impl Fn(Status) + Send + std::marker::Sync + 'static,
    ) -> Result<Self, Error> {
        config.paused = rules.paused;
        let (node, mut events) = Node::start(config).await?;
        let on_status = Arc::new(on_status);

        let (reporter, status) = (node.clone(), on_status.clone());
        let clipboard = Arc::new(Clipboard::watch(rules, move |event| match event {
            Event::Changed { change, from } => {
                let too_large = matches!(change, LocalChange::TooLarge);
                reporter.clipboard_changed(change);
                status(Status::Copied { from, too_large });
            }
            Event::Chosen(change) => {
                reporter.clipboard_changed(change);
                status(Status::Chosen);
            }
            Event::Received => status(Status::Received),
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
                        NodeEvent::History(clips) => on_status(Status::History(clips)),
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

    pub fn id(&self) -> EndpointId {
        self.node.id()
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

    /// Puts a recent clip on the clipboard. That counts as copying it here, so it becomes the
    /// newest clip on every laptop.
    pub fn choose(&self, clip: &Clip) -> Result<(), Error> {
        let Body::Text(text) = &clip.body;
        Ok(self.clipboard.choose(text.clone())?)
    }

    /// Takes a clip out of the history here. Laptops that do not have it yet will not get it.
    pub fn remove_clip(&self, clip: ClipKey) {
        self.node.remove_clip(clip);
    }

    /// Brings back the clip that was removed last, if that was only seconds ago.
    pub fn undo_remove(&self) {
        self.node.undo_remove();
    }

    /// Empties the list of recent clips on this laptop.
    pub fn clear_history(&self) {
        self.node.clear_history();
    }

    /// Changes what this laptop is called on the others.
    pub fn rename(&self, name: &str) {
        self.node.rename(name);
    }

    /// Changes what stays private. Waits for the clipboard thread, so do not call this on a
    /// thread that `on_status` waits for.
    pub fn set_rules(&self, rules: Rules) -> Result<(), Error> {
        let paused = rules.paused;
        // The clipboard comes first. What was copied while paused is then left alone before
        // the network could pass it on.
        let result = self.clipboard.set_rules(rules);
        self.node.set_paused(paused);
        Ok(result?)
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
                tracing::info!("left the clipboard as it was");
                return;
            }
            Err(error) => tracing::warn!(%error, "could not write a received clip"),
        }
        thread::sleep(WRITE_PAUSE);
    }
}

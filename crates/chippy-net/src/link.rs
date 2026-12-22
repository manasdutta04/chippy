//! One connection to a paired laptop.

use std::{sync::Arc, time::Duration};

use chippy_core::{Body, Clip, ClipId, Time};
use iroh::{
    Endpoint, EndpointId,
    endpoint::{Connection, RecvStream, SendStream},
};
use tokio::{sync::mpsc, time::timeout};

use crate::{
    clock,
    wire::{self, Message, VERSION},
};

pub const ALPN: &[u8] = b"chippy/sync/1";

/// How long the two greetings may take.
const GREETING: Duration = Duration::from_secs(10);

/// A connection on which both laptops have said hello.
pub struct Greeted {
    pub connection: Connection,
    /// What the other laptop calls itself.
    pub name: String,
    send: SendStream,
    receive: RecvStream,
}

pub async fn dial(
    endpoint: &Endpoint,
    id: EndpointId,
    name: &str,
    limit: Duration,
) -> Option<Greeted> {
    let greet = async {
        let connection = endpoint.connect(id, ALPN).await.ok()?;
        let (mut send, mut receive) = connection.open_bi().await.ok()?;
        wire::send(&mut send, &hello(name)).await.ok()?;
        let name = read_hello(&mut receive).await?;
        Some(Greeted {
            connection,
            name,
            send,
            receive,
        })
    };
    timeout(limit, greet).await.ok()?
}

pub async fn answer(connection: Connection, name: &str) -> Option<Greeted> {
    let greet = async {
        let (mut send, mut receive) = connection.accept_bi().await.ok()?;
        let their_name = read_hello(&mut receive).await?;
        wire::send(&mut send, &hello(name)).await.ok()?;
        Some(Greeted {
            connection: connection.clone(),
            name: their_name,
            send,
            receive,
        })
    };
    timeout(GREETING, greet).await.ok()?
}

fn hello(name: &str) -> Message {
    Message::Hello {
        version: VERSION,
        name: name.to_owned(),
    }
}

async fn read_hello(receive: &mut RecvStream) -> Option<String> {
    match wire::receive(receive).await {
        // Later versions stay able to talk to this one, so any version is fine.
        Ok((Message::Hello { name, .. }, _)) => Some(name),
        _ => None,
    }
}

/// What a link reports.
pub enum LinkEvent {
    Clip {
        id: ClipId,
        copied_at: Time,
        order: u64,
        body: Option<Body>,
    },
    Ack(ClipId),
    Closed,
}

enum Outgoing {
    Clip(Arc<Clip>),
    Ack(ClipId),
}

/// A connection in use. Closes when dropped.
pub struct Link {
    /// Tells this link apart from others, including earlier ones to the same laptop.
    pub number: usize,
    connection: Connection,
    outgoing: mpsc::UnboundedSender<Outgoing>,
}

impl Link {
    /// Starts reading and writing. `report` gets the link's number with each event.
    pub fn start<F, T>(greeted: Greeted, report: F) -> Self
    where
        F: Fn(usize, LinkEvent) -> T + Send + Sync + 'static,
        T: Future<Output = ()> + Send,
    {
        let Greeted {
            connection,
            send,
            receive,
            ..
        } = greeted;
        let number = connection.stable_id();
        let (outgoing, queue) = mpsc::unbounded_channel();
        tokio::spawn(write(send, queue));
        let reading = connection.clone();
        tokio::spawn(async move {
            read(&reading, receive, |event| report(number, event)).await;
            // Also ends the writer. Nothing sensible can follow a bad message.
            reading.close(2u32.into(), b"");
            report(number, LinkEvent::Closed).await;
        });
        Link {
            number,
            connection,
            outgoing,
        }
    }

    /// A clip that cannot be sent stays unacknowledged, so it goes out on the next link.
    pub fn send(&self, clip: Arc<Clip>) {
        let _ = self.outgoing.send(Outgoing::Clip(clip));
    }

    pub fn acknowledge(&self, id: ClipId) {
        let _ = self.outgoing.send(Outgoing::Ack(id));
    }

    pub fn is_relayed(&self) -> bool {
        self.connection
            .paths()
            .iter()
            .any(|path| path.is_selected() && path.is_relay())
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.connection.close(0u32.into(), b"");
    }
}

async fn write(mut send: SendStream, mut queue: mpsc::UnboundedReceiver<Outgoing>) {
    while let Some(next) = queue.recv().await {
        let message = match next {
            Outgoing::Ack(id) => Message::Ack(id),
            // The age is worked out last, so time spent waiting here counts.
            Outgoing::Clip(clip) => Message::Clip {
                id: clip.id,
                age: clock::now().since(clip.copied_at),
                order: clip.order,
                body: Some(clip.body.clone()),
            },
        };
        if wire::send(&mut send, &message).await.is_err() {
            return;
        }
    }
}

async fn read<T: Future<Output = ()>>(
    connection: &Connection,
    mut receive: RecvStream,
    report: impl Fn(LinkEvent) -> T,
) {
    loop {
        match wire::receive(&mut receive).await {
            Ok((
                Message::Clip {
                    id,
                    age,
                    order,
                    body,
                },
                arrived,
            )) => {
                let travelled = round_trip(connection) / 2;
                let copied_at = arrived.minus(age.saturating_add(travelled));
                report(LinkEvent::Clip {
                    id,
                    copied_at,
                    order,
                    body,
                })
                .await;
            }
            Ok((Message::Ack(id), _)) => report(LinkEvent::Ack(id)).await,
            Ok(_) => {}
            Err(error) => {
                tracing::debug!(%error, "link ended");
                return;
            }
        }
    }
}

fn round_trip(connection: &Connection) -> Duration {
    connection
        .paths()
        .iter()
        .find(|path| path.is_selected())
        .map_or(Duration::ZERO, |path| path.rtt())
}

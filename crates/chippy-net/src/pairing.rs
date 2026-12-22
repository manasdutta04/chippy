//! Pairing with a ticket.
//!
//! The ticket holds the address and public key of the laptop that made it, plus a random
//! secret. The connection is already encrypted and proves both keys, so showing the secret is
//! enough to prove that the other laptop was given the ticket. This is for M1 only: short
//! codes need a password-authenticated key exchange, which comes with M4.

use std::{fmt, str::FromStr, time::Duration};

use chippy_core::Time;
use iroh::{Endpoint, EndpointAddr, endpoint::Connection};
use iroh_tickets::{ParseError, Ticket as TicketFormat};
use serde::{Deserialize, Serialize};
use subtle::ConstantTimeEq;
use tokio::time::timeout;

use crate::{
    clock,
    node::Peer,
    wire::{self, Message, Secret, WireError},
};

pub const ALPN: &[u8] = b"chippy/pair/1";

const LIFETIME: Duration = Duration::from_secs(10 * 60);
const STEP: Duration = Duration::from_secs(20);

#[derive(Debug, thiserror::Error)]
pub enum PairError {
    #[error("that isn't a Chippy ticket")]
    NotATicket,
    #[error("that ticket is from this laptop")]
    OwnTicket,
    #[error("the other laptop can't be reached")]
    Unreachable,
    #[error("that ticket was already used or has expired")]
    Refused,
    #[error("Chippy is shutting down")]
    Stopped,
}

/// Everything another laptop needs to pair with this one, once.
#[derive(Clone, Serialize, Deserialize)]
pub struct Ticket {
    pub(crate) addr: EndpointAddr,
    secret: [u8; 32],
}

impl TicketFormat for Ticket {
    const KIND: &'static str = "chippy";

    fn encode_bytes(&self) -> Vec<u8> {
        // Writing plain data to memory has no way to fail. An empty ticket would be refused.
        postcard::to_stdvec(self).unwrap_or_default()
    }

    fn decode_bytes(bytes: &[u8]) -> Result<Self, ParseError> {
        Ok(postcard::from_bytes(bytes)?)
    }
}

impl Ticket {
    /// Whether some copied text is a ticket. Tickets are never recorded or synced.
    pub fn is_ticket(text: &str) -> bool {
        text.trim().parse::<Ticket>().is_ok()
    }
}

impl fmt::Display for Ticket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.encode_string())
    }
}

impl FromStr for Ticket {
    type Err = PairError;

    fn from_str(text: &str) -> Result<Self, PairError> {
        Self::decode_string(text.trim()).map_err(|_| PairError::NotATicket)
    }
}

/// Never prints the secret.
impl fmt::Debug for Ticket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Ticket(hidden)")
    }
}

/// The ticket this laptop has given out, if one is still good. Making a new one cancels it.
pub struct Offer {
    secret: Secret,
    expires: Time,
}

impl Offer {
    pub fn new(addr: EndpointAddr) -> (Self, Ticket) {
        let secret: [u8; 32] = rand::random();
        let offer = Offer {
            secret: Secret(secret),
            expires: Time(clock::now().0 + LIFETIME),
        };
        (offer, Ticket { addr, secret })
    }

    pub fn accepts(&self, secret: &Secret, now: Time) -> bool {
        now < self.expires && bool::from(self.secret.0.ct_eq(&secret.0))
    }
}

/// Uses a ticket from another laptop.
pub async fn join(endpoint: &Endpoint, ticket: &Ticket, name: &str) -> Result<Peer, PairError> {
    let unreachable = |_| PairError::Unreachable;
    let connection = timeout(STEP, endpoint.connect(ticket.addr.clone(), ALPN))
        .await
        .map_err(unreachable)?
        .map_err(|_| PairError::Unreachable)?;
    let exchange = async {
        let (mut send, mut receive) = connection.open_bi().await.map_err(|_| WireError::Closed)?;
        let request = Message::Pair {
            secret: Secret(ticket.secret),
            name: name.to_owned(),
        };
        wire::send(&mut send, &request).await?;
        wire::receive(&mut receive).await
    };
    let answer = timeout(STEP, exchange).await.map_err(unreachable)?;
    connection.close(0u32.into(), b"done");
    match answer {
        Ok((Message::Paired { name }, _)) => Ok(Peer {
            id: connection.remote_id(),
            name,
        }),
        _ => Err(PairError::Refused),
    }
}

/// Reads the request from a laptop that wants to pair.
pub async fn read_request(connection: &Connection) -> Option<Request> {
    let exchange = async {
        let (send, mut receive) = connection.accept_bi().await.ok()?;
        match wire::receive(&mut receive).await {
            Ok((Message::Pair { secret, name }, _)) => Some(Request {
                peer: Peer {
                    id: connection.remote_id(),
                    name,
                },
                secret,
                connection: connection.clone(),
                send,
            }),
            _ => None,
        }
    };
    timeout(STEP, exchange).await.ok()?
}

pub struct Request {
    pub peer: Peer,
    pub secret: Secret,
    connection: Connection,
    send: iroh::endpoint::SendStream,
}

impl Request {
    pub fn refuse(self) {
        self.connection.close(1u32.into(), b"refused");
    }

    pub async fn accept(mut self, name: &str) {
        let answer = Message::Paired {
            name: name.to_owned(),
        };
        if wire::send(&mut self.send, &answer).await.is_ok() && self.send.finish().is_ok() {
            // The other side closes once it has read the answer.
            let _ = timeout(STEP, self.connection.closed()).await;
        }
    }
}

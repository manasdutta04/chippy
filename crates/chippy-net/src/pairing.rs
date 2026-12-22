//! Pairing, with a ticket or a code.
//!
//! A ticket holds the public key of the laptop that made it, plus a random secret. Its address
//! is looked up, as it is for every later connection, which keeps tickets short and free of IP
//! addresses.
//! The connection is already encrypted and proves both keys, so showing the secret is enough to
//! prove that the other laptop was given the ticket. A code is too short to send like that, and
//! `code.rs` says what happens instead.

use std::{fmt, str::FromStr, time::Duration};

use chippy_core::Time;
use iroh::{
    Endpoint, EndpointId,
    endpoint::{Connection, ConnectionError, SendStream},
};
use iroh_tickets::{ParseError, Ticket as TicketFormat};
use subtle::ConstantTimeEq;
use tokio::time::timeout;

use crate::{
    clock,
    code::{Code, Exchange, Refusal},
    node::Peer,
    wire::{self, Message, Secret, WireError},
};

pub const ALPN: &[u8] = b"chippy/pair/1";

const LIFETIME: Duration = Duration::from_secs(10 * 60);
const STEP: Duration = Duration::from_secs(20);

/// Sent when closing a connection, so the other laptop can say what went wrong.
const REFUSED: u32 = 1;
const WRONG_CODE: u32 = 3;
const LOCKED: u32 = 4;

#[derive(Debug, thiserror::Error)]
pub enum PairError {
    #[error("that isn't a Chippy ticket")]
    NotATicket,
    #[error("that ticket is from this laptop")]
    OwnTicket,
    #[error("the other laptop can't be reached")]
    Unreachable,
    #[error("that ticket or code was already used or has expired")]
    Refused,
    #[error("that code didn't match")]
    WrongCode,
    #[error("that code was wrong too often and no longer works")]
    Locked,
    #[error("Chippy is shutting down")]
    Stopped,
}

/// Everything another laptop needs to pair with this one, once.
#[derive(Clone)]
pub struct Ticket {
    pub(crate) id: EndpointId,
    secret: Secret<16>,
}

impl TicketFormat for Ticket {
    const KIND: &'static str = "chippy";

    fn encode_bytes(&self) -> Vec<u8> {
        [self.id.as_bytes().as_slice(), &self.secret.0].concat()
    }

    fn decode_bytes(bytes: &[u8]) -> Result<Self, ParseError> {
        let parts = bytes.split_first_chunk::<32>().and_then(|(id, secret)| {
            let id = EndpointId::from_bytes(id).ok()?;
            Some((id, Secret(secret.try_into().ok()?)))
        });
        let (id, secret) = parts.ok_or(ParseError::verification_failed("not a ticket"))?;
        Ok(Ticket { id, secret })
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
    secret: Secret<16>,
    expires: Time,
}

impl Offer {
    pub fn new(id: EndpointId) -> (Self, Ticket) {
        let secret = Secret(rand::random());
        let offer = Offer {
            secret,
            expires: Time(clock::now().0 + LIFETIME),
        };
        (offer, Ticket { id, secret })
    }

    pub fn accepts(&self, secret: &Secret<16>, now: Time) -> bool {
        now < self.expires && bool::from(self.secret.0.ct_eq(&secret.0))
    }
}

/// Uses a ticket from another laptop.
pub async fn join(endpoint: &Endpoint, ticket: &Ticket, name: &str) -> Result<Peer, PairError> {
    let connection = connect(endpoint, ticket.id).await?;
    let exchange = async {
        let (mut send, mut receive) = connection.open_bi().await.map_err(|_| WireError::Closed)?;
        let request = Message::Pair {
            secret: ticket.secret,
            name: name.to_owned(),
        };
        wire::send(&mut send, &request).await?;
        wire::receive(&mut receive).await
    };
    let answer = timeout(STEP, exchange)
        .await
        .map_err(|_| PairError::Unreachable)?;
    connection.close(0u32.into(), b"done");
    match answer {
        Ok((Message::Paired { name }, _)) => Ok(Peer {
            id: connection.remote_id(),
            name,
        }),
        _ => Err(PairError::Refused),
    }
}

/// Uses the code that another laptop is showing.
pub async fn join_with_code(
    endpoint: &Endpoint,
    id: EndpointId,
    code: &Code,
    name: &str,
) -> Result<Peer, PairError> {
    let connection = connect(endpoint, id).await?;
    let exchange = async {
        let (mut send, mut receive) = connection.open_bi().await.map_err(|_| WireError::Closed)?;
        let (exchange, half) = Exchange::typed(code, endpoint.id(), id);
        wire::send(&mut send, &Message::Exchange(half)).await?;
        let (Message::Exchange(half), _) = wire::receive(&mut receive).await? else {
            return Err(WireError::Malformed);
        };
        let proofs = exchange.finish(&half).ok_or(WireError::Malformed)?;
        let confirm = Message::Confirm {
            proof: proofs.mine,
            name: name.to_owned(),
        };
        wire::send(&mut send, &confirm).await?;
        match wire::receive(&mut receive).await? {
            (Message::Confirm { proof, name }, _) => Ok((proofs.match_with(&proof), name)),
            _ => Err(WireError::Malformed),
        }
    };
    let answer = timeout(STEP, exchange)
        .await
        .map_err(|_| PairError::Unreachable)?;
    let ended = connection.close_reason();
    connection.close(0u32.into(), b"done");
    match answer {
        Ok((true, name)) => Ok(Peer { id, name }),
        // It said yes without knowing the code, so it is not the laptop that shows it.
        Ok((false, _)) => Err(PairError::WrongCode),
        Err(_) => Err(match ended {
            Some(ConnectionError::ApplicationClosed(close)) => match close.error_code {
                code if code == WRONG_CODE.into() => PairError::WrongCode,
                code if code == LOCKED.into() => PairError::Locked,
                _ => PairError::Refused,
            },
            _ => PairError::Unreachable,
        }),
    }
}

async fn connect(endpoint: &Endpoint, id: EndpointId) -> Result<Connection, PairError> {
    match timeout(STEP, endpoint.connect(id, ALPN)).await {
        Ok(Ok(connection)) => Ok(connection),
        _ => Err(PairError::Unreachable),
    }
}

/// Hears out a laptop that wants to pair. `code` is what this laptop is showing.
pub async fn read_request(
    connection: &Connection,
    me: EndpointId,
    code: Option<Code>,
) -> Option<Request> {
    let them = connection.remote_id();
    let exchange = async {
        let (mut send, mut receive) = connection.accept_bi().await.ok()?;
        let (claim, name) = match wire::receive(&mut receive).await.ok()?.0 {
            Message::Pair { secret, name } => (Claim::Ticket(secret), name),
            Message::Exchange(half) => {
                let code = code?;
                let (exchange, my_half) = Exchange::showed(&code, me, them);
                let proofs = exchange.finish(&half)?;
                wire::send(&mut send, &Message::Exchange(my_half))
                    .await
                    .ok()?;
                let (Message::Confirm { proof, name }, _) =
                    wire::receive(&mut receive).await.ok()?
                else {
                    return None;
                };
                let claim = Claim::Code {
                    code,
                    matches: proofs.match_with(&proof),
                    answer: proofs.mine,
                };
                (claim, name)
            }
            _ => return None,
        };
        Some(Request {
            peer: Peer { id: them, name },
            claim,
            connection: connection.clone(),
            send,
        })
    };
    let request = timeout(STEP, exchange).await.ok().flatten();
    if request.is_none() {
        connection.close(REFUSED.into(), b"refused");
    }
    request
}

/// Why the other laptop thinks it may pair.
pub enum Claim {
    Ticket(Secret<16>),
    Code {
        /// The code that was showing when it connected.
        code: Code,
        matches: bool,
        /// Shows the other laptop that this one knows the code. Only sent if it matched.
        answer: Secret<32>,
    },
}

pub struct Request {
    pub peer: Peer,
    pub claim: Claim,
    connection: Connection,
    send: SendStream,
}

impl Request {
    pub fn refuse(self, why: Refusal) {
        let code = match why {
            Refusal::Expired => REFUSED,
            Refusal::Wrong => WRONG_CODE,
            Refusal::Locked => LOCKED,
        };
        self.connection.close(code.into(), b"refused");
    }

    pub async fn accept(mut self, name: &str) {
        let name = name.to_owned();
        let answer = match self.claim {
            Claim::Ticket(_) => Message::Paired { name },
            Claim::Code { answer, .. } => Message::Confirm {
                proof: answer,
                name,
            },
        };
        if wire::send(&mut self.send, &answer).await.is_ok() && self.send.finish().is_ok() {
            // The other side closes once it has read the answer.
            let _ = timeout(STEP, self.connection.closed()).await;
        }
    }
}

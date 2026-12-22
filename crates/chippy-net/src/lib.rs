//! Connects paired laptops and moves clips between them.
//!
//! [`Node`] is the only entry point. Tell it what changed on the clipboard, and it reports
//! what to write there. `docs/PROTOCOL.md` describes what goes over the wire.

mod clock;
mod code;
mod group;
mod lan;
mod link;
mod node;
mod pairing;
mod wire;

pub use clock::now;
pub use code::{CODE_LIFETIME, Code};
pub use iroh::{EndpointId, SecretKey, address_lookup::memory::MemoryLookup};
pub use node::{Config, Network, Node, NodeEvent, Peer, PeerStatus, Reach, StartError};
pub use pairing::{PairError, Ticket};

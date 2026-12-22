//! Messages between laptops.
//!
//! Every message is a type byte, a big-endian length and that many bytes. Types this version
//! does not know are skipped, so later versions can add some. Everything read here is
//! untrusted.

use std::{str, sync::Arc, time::Duration};

use chippy_core::{Body, ClipId, MAX_TEXT_BYTES, Time};
use iroh::endpoint::{RecvStream, SendStream};

use crate::clock;

pub const VERSION: u16 = 1;

const CLIP_HEADER: usize = 8 + 8 + 8 + 8 + 1;
const MAX_PAYLOAD: usize = MAX_TEXT_BYTES + CLIP_HEADER;
const MAX_NAME_BYTES: usize = 256;

const HELLO: u8 = 1;
const CLIP: u8 = 2;
const ACK: u8 = 3;
const PAIR: u8 = 4;
const PAIRED: u8 = 5;
const EXCHANGE: u8 = 6;
const CONFIRM: u8 = 7;

const FORMAT_TEXT: u8 = 0;
/// A side marker and a point on the curve.
const EXCHANGE_BYTES: usize = 33;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// First on every sync connection, in both directions.
    Hello {
        version: u16,
        name: String,
    },
    Clip {
        id: ClipId,
        age: Duration,
        order: u64,
        /// `None` when a newer version sent a kind of clip this one does not know.
        body: Option<Body>,
    },
    Ack(ClipId),
    /// Asks to pair, with the secret from the ticket.
    Pair {
        secret: Secret<16>,
        name: String,
    },
    Paired {
        name: String,
    },
    /// One half of the exchange that checks a pairing code.
    Exchange(Vec<u8>),
    /// Shows that the sender knows the pairing code.
    Confirm {
        proof: Secret<32>,
        name: String,
    },
}

/// Something only used once: what a pairing ticket holds, or proof of knowing a code.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Secret<const N: usize>(pub [u8; N]);

impl<const N: usize> std::fmt::Debug for Secret<N> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(hidden)")
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum WireError {
    #[error("the connection ended")]
    Closed,
    #[error("a message was too long")]
    TooLong,
    #[error("a message was malformed")]
    Malformed,
}

impl Message {
    fn encode(&self) -> Vec<u8> {
        let (kind, payload) = match self {
            Message::Hello { version, name } => {
                (HELLO, [&version.to_be_bytes(), name.as_bytes()].concat())
            }
            Message::Clip {
                id,
                age,
                order,
                body,
            } => {
                let text = match body {
                    Some(Body::Text(text)) => text.as_bytes(),
                    None => &[],
                };
                let age = u64::try_from(age.as_millis()).unwrap_or(u64::MAX);
                let content = [
                    &encode_id(*id)[..],
                    &age.to_be_bytes(),
                    &order.to_be_bytes(),
                    &[FORMAT_TEXT],
                    text,
                ]
                .concat();
                (CLIP, content)
            }
            Message::Ack(id) => (ACK, encode_id(*id).to_vec()),
            Message::Pair { secret, name } => {
                (PAIR, [secret.0.as_slice(), name.as_bytes()].concat())
            }
            Message::Paired { name } => (PAIRED, name.as_bytes().to_vec()),
            Message::Exchange(half) => (EXCHANGE, half.clone()),
            Message::Confirm { proof, name } => {
                (CONFIRM, [proof.0.as_slice(), name.as_bytes()].concat())
            }
        };
        let mut frame = Vec::with_capacity(5 + payload.len());
        frame.push(kind);
        // Payloads are built above from content that is already limited to about 1 MB.
        frame.extend(
            u32::try_from(payload.len())
                .unwrap_or(u32::MAX)
                .to_be_bytes(),
        );
        frame.extend(payload);
        frame
    }

    /// `Ok(None)` means a type this version does not know.
    fn decode(kind: u8, payload: &[u8]) -> Result<Option<Self>, WireError> {
        let message = match kind {
            HELLO => {
                let (version, name) = split::<2>(payload)?;
                Message::Hello {
                    version: u16::from_be_bytes(version),
                    name: decode_name(name)?,
                }
            }
            CLIP => {
                let (id, rest) = decode_id(payload)?;
                let (age, rest) = split::<8>(rest)?;
                let (order, rest) = split::<8>(rest)?;
                let ([format], content) = split::<1>(rest)?;
                let body = match format {
                    FORMAT_TEXT if content.len() > MAX_TEXT_BYTES => {
                        return Err(WireError::TooLong);
                    }
                    FORMAT_TEXT => {
                        let text = str::from_utf8(content).map_err(|_| WireError::Malformed)?;
                        Some(Body::Text(Arc::from(text)))
                    }
                    _ => None,
                };
                Message::Clip {
                    id,
                    age: Duration::from_millis(u64::from_be_bytes(age)),
                    order: u64::from_be_bytes(order),
                    body,
                }
            }
            ACK => match decode_id(payload)? {
                (id, []) => Message::Ack(id),
                _ => return Err(WireError::Malformed),
            },
            PAIR => {
                let (secret, name) = split::<16>(payload)?;
                Message::Pair {
                    secret: Secret(secret),
                    name: decode_name(name)?,
                }
            }
            PAIRED => Message::Paired {
                name: decode_name(payload)?,
            },
            EXCHANGE if payload.len() == EXCHANGE_BYTES => Message::Exchange(payload.to_vec()),
            EXCHANGE => return Err(WireError::Malformed),
            CONFIRM => {
                let (proof, name) = split::<32>(payload)?;
                Message::Confirm {
                    proof: Secret(proof),
                    name: decode_name(name)?,
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(message))
    }
}

fn split<const N: usize>(bytes: &[u8]) -> Result<([u8; N], &[u8]), WireError> {
    let (head, rest) = bytes.split_first_chunk::<N>().ok_or(WireError::Malformed)?;
    Ok((*head, rest))
}

fn encode_id(id: ClipId) -> [u8; 16] {
    let mut bytes = [0; 16];
    bytes[..8].copy_from_slice(&id.session.to_be_bytes());
    bytes[8..].copy_from_slice(&id.number.to_be_bytes());
    bytes
}

fn decode_id(bytes: &[u8]) -> Result<(ClipId, &[u8]), WireError> {
    let (session, rest) = split::<8>(bytes)?;
    let (number, rest) = split::<8>(rest)?;
    let id = ClipId {
        session: u64::from_be_bytes(session),
        number: u64::from_be_bytes(number),
    };
    Ok((id, rest))
}

fn decode_name(bytes: &[u8]) -> Result<String, WireError> {
    if bytes.len() > MAX_NAME_BYTES {
        return Err(WireError::TooLong);
    }
    let name = str::from_utf8(bytes).map_err(|_| WireError::Malformed)?;
    Ok(clean_name(name))
}

/// The name of another laptop, made safe to show.
pub fn clean_name(name: &str) -> String {
    let name = chippy_core::clean_name(name);
    if name.is_empty() {
        "Laptop".to_owned()
    } else {
        name
    }
}

pub async fn send(stream: &mut SendStream, message: &Message) -> Result<(), WireError> {
    stream
        .write_all(&message.encode())
        .await
        .map_err(|_| WireError::Closed)
}

/// Reads the next message this version knows, and when it started to arrive.
pub async fn receive(stream: &mut RecvStream) -> Result<(Message, Time), WireError> {
    loop {
        let mut header = [0; 5];
        read(stream, &mut header).await?;
        // Taken before the content, so a large clip on a slow network does not look newer.
        let arrived = clock::now();
        let [kind, length @ ..] = header;
        let length = usize::try_from(u32::from_be_bytes(length)).unwrap_or(usize::MAX);
        if length > MAX_PAYLOAD {
            return Err(WireError::TooLong);
        }
        let mut payload = vec![0; length];
        read(stream, &mut payload).await?;
        if let Some(message) = Message::decode(kind, &payload)? {
            return Ok((message, arrived));
        }
    }
}

async fn read(stream: &mut RecvStream, buffer: &mut [u8]) -> Result<(), WireError> {
    stream
        .read_exact(buffer)
        .await
        .map_err(|_| WireError::Closed)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn round_trip(message: &Message) -> Message {
        let frame = message.encode();
        let length = u32::from_be_bytes(frame[1..5].try_into().unwrap()) as usize;
        assert_eq!(length, frame.len() - 5);
        Message::decode(frame[0], &frame[5..]).unwrap().unwrap()
    }

    #[test]
    fn messages_survive_the_trip() {
        let id = ClipId {
            session: 7,
            number: 9,
        };
        for message in [
            Message::Hello {
                version: 1,
                name: "MacBook".into(),
            },
            Message::Clip {
                id,
                age: Duration::from_millis(1234),
                order: 5,
                body: Some(Body::Text(" tabs\t\r\nবাংলা ".into())),
            },
            Message::Ack(id),
            Message::Pair {
                secret: Secret([3; 16]),
                name: "ThinkPad".into(),
            },
            Message::Paired {
                name: "MacBook".into(),
            },
            Message::Exchange(vec![4; EXCHANGE_BYTES]),
            Message::Confirm {
                proof: Secret([5; 32]),
                name: "ThinkPad".into(),
            },
        ] {
            assert_eq!(round_trip(&message), message);
        }
    }

    #[test]
    fn newer_message_types_and_clip_formats_are_not_errors() {
        assert_eq!(Message::decode(200, b"future"), Ok(None));
        let mut frame = Message::Clip {
            id: ClipId {
                session: 1,
                number: 1,
            },
            age: Duration::ZERO,
            order: 1,
            body: None,
        }
        .encode();
        frame[4 + CLIP_HEADER] = 9;
        frame.extend([0xff; 4]);
        let clip = Message::decode(CLIP, &frame[5..]).unwrap().unwrap();
        assert!(matches!(clip, Message::Clip { body: None, .. }));
    }

    #[test]
    fn bad_input_is_refused() {
        assert_eq!(Message::decode(ACK, &[0; 17]), Err(WireError::Malformed));
        for (kind, length) in [(EXCHANGE, 32), (EXCHANGE, 34), (CONFIRM, 31)] {
            let payload = vec![0; length];
            assert_eq!(Message::decode(kind, &payload), Err(WireError::Malformed));
        }
        assert_eq!(
            Message::decode(CLIP, &[0; CLIP_HEADER - 1]),
            Err(WireError::Malformed)
        );
        let mut clip = vec![0; CLIP_HEADER];
        clip.push(0xff);
        assert_eq!(Message::decode(CLIP, &clip), Err(WireError::Malformed));
        let long = vec![b'x'; CLIP_HEADER + MAX_TEXT_BYTES + 1];
        let long = [&[0; CLIP_HEADER], &long[CLIP_HEADER..]].concat();
        assert_eq!(Message::decode(CLIP, &long), Err(WireError::TooLong));
    }

    #[test]
    fn names_are_made_safe_to_show() {
        assert_eq!(clean_name("  Mac\nBook\u{202e} "), "MacBook");
        assert_eq!(clean_name("\u{7}"), "Laptop");
    }

    /// A real message, so that damage to it reaches further than random bytes would.
    fn message() -> impl Strategy<Value = Message> {
        let id =
            (any::<u64>(), any::<u64>()).prop_map(|(session, number)| ClipId { session, number });
        let clip = (id.clone(), any::<u32>(), any::<u64>(), ".{0,40}");
        prop_oneof![
            (any::<u16>(), ".{0,60}").prop_map(|(version, name)| Message::Hello { version, name }),
            clip.prop_map(|(id, age, order, text)| Message::Clip {
                id,
                age: Duration::from_millis(age.into()),
                order,
                body: Some(Body::Text(text.into())),
            }),
            id.prop_map(Message::Ack),
            (any::<[u8; 16]>(), ".{0,60}").prop_map(|(secret, name)| Message::Pair {
                secret: Secret(secret),
                name,
            }),
            ".{0,60}".prop_map(|name| Message::Paired { name }),
            prop::collection::vec(any::<u8>(), EXCHANGE_BYTES).prop_map(Message::Exchange),
            (any::<[u8; 32]>(), ".{0,60}").prop_map(|(proof, name)| Message::Confirm {
                proof: Secret(proof),
                name,
            }),
        ]
    }

    /// Whatever the parser lets through is within the limits and safe to pass on.
    fn is_acceptable(kind: u8, payload: &[u8]) -> bool {
        match Message::decode(kind, payload) {
            Err(_) | Ok(None) => true,
            Ok(Some(message)) => {
                let is_small = match &message {
                    Message::Hello { name, .. }
                    | Message::Pair { name, .. }
                    | Message::Paired { name }
                    | Message::Confirm { name, .. } => clean_name(name) == *name,
                    // A kind of clip from a newer version, which this one never sends.
                    Message::Clip { body: None, .. } => return true,
                    Message::Clip {
                        body: Some(Body::Text(text)),
                        ..
                    } => text.len() <= MAX_TEXT_BYTES,
                    Message::Ack(_) | Message::Exchange(_) => true,
                };
                is_small && round_trip(&message) == message
            }
        }
    }

    proptest! {
        #[test]
        fn random_input_does_no_harm(kind in 0..10u8, payload in prop::collection::vec(any::<u8>(), 0..400)) {
            prop_assert!(is_acceptable(kind, &payload));
        }

        #[test]
        fn damaged_messages_do_no_harm(
            message in message(),
            kind in prop::option::of(0..10u8),
            damage in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 0..4),
            cut in prop::option::of(any::<prop::sample::Index>()),
            extra in prop::collection::vec(any::<u8>(), 0..8),
        ) {
            let mut frame = message.encode();
            for (place, value) in damage {
                let place = place.index(frame.len());
                frame[place] = value;
            }
            if let Some(cut) = cut {
                frame.truncate(5 + cut.index(frame.len() - 4));
            }
            frame.extend(extra);
            prop_assert!(is_acceptable(kind.unwrap_or(frame[0]), &frame[5..]));
        }

        #[test]
        fn any_text_arrives_unchanged(text in ".*", session: u64, number: u64) {
            let message = Message::Clip {
                id: ClipId { session, number },
                age: Duration::ZERO,
                order: 1,
                body: Some(Body::Text(text.into())),
            };
            prop_assert_eq!(round_trip(&message), message);
        }
    }
}

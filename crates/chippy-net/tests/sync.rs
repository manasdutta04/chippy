//! Real connections between nodes on this computer, with fake clipboards.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use chippy_core::{Body, LocalChange};
use chippy_net::{
    Config, MemoryLookup, Network, Node, NodeEvent, PairError, Peer, PeerStatus, Reach, SecretKey,
    Ticket,
};
use iroh::{Endpoint, endpoint::presets};
use tokio::{sync::mpsc::UnboundedReceiver, time::timeout};

const PATIENCE: Duration = Duration::from_secs(20);
const SYNC: &[u8] = b"chippy/sync/1";

struct Laptop {
    node: Node,
    events: UnboundedReceiver<NodeEvent>,
    peers: Vec<PeerStatus>,
    changes: u64,
}

impl Laptop {
    async fn start(table: &MemoryLookup, key: &SecretKey, name: &str, peers: Vec<Peer>) -> Self {
        let (node, events) = Node::start(Config {
            secret_key: key.clone(),
            name: name.into(),
            peers,
            network: Network::Loopback(table.clone()),
        })
        .await
        .unwrap();
        table.set_endpoint_info(node.addr());
        Laptop {
            node,
            events,
            peers: Vec::new(),
            changes: 0,
        }
    }

    fn peer(&self, name: &str) -> Peer {
        Peer {
            id: self.node.id(),
            name: name.into(),
        }
    }

    fn copy(&mut self, text: &str) {
        self.changes += 1;
        self.node
            .clipboard_changed(LocalChange::Copied(Body::Text(text.into())));
    }

    /// The next text to put on the clipboard.
    async fn written(&mut self) -> (String, u64) {
        let next = async {
            loop {
                match self.events.recv().await.expect("the node stopped") {
                    NodeEvent::Write {
                        body: Body::Text(text),
                        after,
                    } => return (text.to_string(), after),
                    NodeEvent::Peers(peers) => self.peers = peers,
                }
            }
        };
        timeout(PATIENCE, next).await.expect("nothing arrived")
    }

    async fn nothing_written(&mut self) {
        let quiet = timeout(Duration::from_millis(400), self.events.recv());
        if let Ok(Some(NodeEvent::Write { .. })) = quiet.await {
            panic!("something was written");
        }
    }

    async fn until(&mut self, ready: impl Fn(&[PeerStatus]) -> bool) {
        let wait = async {
            while !ready(&self.peers) {
                match self.events.recv().await.expect("the node stopped") {
                    NodeEvent::Peers(peers) => self.peers = peers,
                    NodeEvent::Write { .. } => panic!("something was written"),
                }
            }
        };
        timeout(PATIENCE, wait)
            .await
            .expect("the laptops did not get there");
    }

    async fn connected(&mut self) {
        self.until(|peers| peers.iter().any(|peer| peer.reach != Reach::Offline))
            .await;
    }
}

async fn pair() -> (MemoryLookup, [SecretKey; 2], Laptop, Laptop) {
    let table = MemoryLookup::new();
    let keys = [SecretKey::generate(), SecretKey::generate()];
    let mut a = Laptop::start(&table, &keys[0], "MacBook", vec![]).await;
    let mut b = Laptop::start(&table, &keys[1], "ThinkPad", vec![]).await;
    let ticket: Ticket = a.node.offer().await.unwrap().to_string().parse().unwrap();
    let peer = b.node.join(&ticket).await.unwrap();
    assert_eq!(peer, a.peer("MacBook"));
    a.connected().await;
    b.connected().await;
    assert_eq!(a.peers[0].peer, b.peer("ThinkPad"));
    (table, keys, a, b)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_ticket_pairs_two_laptops_and_text_goes_both_ways() {
    let (_, _, mut a, mut b) = pair().await;
    let text = "  tabs\there\r\nनमस्ते বাংলা 👩‍👩‍👧  \n";
    a.copy(text);
    assert_eq!(b.written().await, (text.into(), 0));
    b.copy("and back");
    assert_eq!(a.written().await, ("and back".into(), 1));
    // The largest text that syncs.
    let large = "x".repeat(chippy_core::MAX_TEXT_BYTES);
    a.copy(&large);
    assert_eq!(b.written().await.0.len(), large.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_thousand_copies_arrive_once_with_no_echo() {
    let (_, _, mut a, mut b) = pair().await;
    for number in 0..1000 {
        let text = format!("copy {number}");
        let (from, to) = if number % 2 == 0 {
            (&mut a, &mut b)
        } else {
            (&mut b, &mut a)
        };
        from.copy(&text);
        assert_eq!(to.written().await.0, text);
        // Some clipboard tools copy what they see again. That must not travel back.
        to.copy(&text);
    }
    a.nothing_written().await;
    b.nothing_written().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn missed_clips_arrive_after_a_restart_on_another_address() {
    let (table, keys, mut a, b) = pair().await;
    let peers = vec![a.peer("MacBook")];
    b.node.close().await;
    a.until(|peers| peers[0].reach == Reach::Offline).await;
    a.copy("first missed");
    a.copy("second missed");
    let mut b = Laptop::start(&table, &keys[1], "ThinkPad", peers).await;
    // Newest first, so the clipboard is written only once.
    assert_eq!(b.written().await.0, "second missed");
    b.nothing_written().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_ticket_works_once() {
    let table = MemoryLookup::new();
    let start = |name| {
        let table = table.clone();
        async move { Laptop::start(&table, &SecretKey::generate(), name, vec![]).await }
    };
    let (a, b, c) = (start("a").await, start("b").await, start("c").await);
    let replaced = a.node.offer().await.unwrap();
    let ticket = a.node.offer().await.unwrap();
    assert!(matches!(
        b.node.join(&replaced).await,
        Err(PairError::Refused)
    ));
    assert!(matches!(
        a.node.join(&ticket).await,
        Err(PairError::OwnTicket)
    ));
    b.node.join(&ticket).await.unwrap();
    assert!(matches!(
        c.node.join(&ticket).await,
        Err(PairError::Refused | PairError::Unreachable)
    ));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copied_ticket_is_not_synced() {
    let (_, _, mut a, mut b) = pair().await;
    let ticket = a.node.offer().await.unwrap().to_string();
    assert!(!format!("{:?}", ticket.parse::<Ticket>().unwrap()).contains(&ticket[10..30]));
    a.copy(&format!("{ticket}\n"));
    b.nothing_written().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_laptop_is_cut_off() {
    let (_, _, mut a, mut b) = pair().await;
    a.node.remove(b.node.id());
    a.until(<[_]>::is_empty).await;
    b.until(|peers| peers[0].reach == Reach::Offline).await;
    a.copy("not for you");
    b.copy("not for you either");
    a.nothing_written().await;
    b.nothing_written().await;
}

async fn raw_endpoint(table: &MemoryLookup, key: SecretKey) -> Endpoint {
    Endpoint::builder(presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .secret_key(key)
        .alpns(vec![])
        .address_lookup(table.clone())
        .bind()
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stranger_is_disconnected() {
    let table = MemoryLookup::new();
    let a = Laptop::start(&table, &SecretKey::generate(), "a", vec![]).await;
    let stranger = raw_endpoint(&table, SecretKey::generate()).await;
    let connection = stranger.connect(a.node.addr(), SYNC).await.unwrap();
    timeout(PATIENCE, connection.closed()).await.unwrap();
}

/// A paired laptop that has been taken over sends whatever it likes.
#[tokio::test(flavor = "multi_thread")]
async fn bad_messages_end_the_connection_and_nothing_else() {
    let table = MemoryLookup::new();
    let keys = [SecretKey::generate(), SecretKey::generate()];
    let bad = Peer {
        id: keys[1].public(),
        name: "bad".into(),
    };
    let mut a = Laptop::start(&table, &keys[0], "a", vec![bad]).await;
    let endpoint = raw_endpoint(&table, keys[1].clone()).await;

    let hello = [&[1, 0, 0, 0, 5, 0, 1][..], b"bad"].concat();
    let too_long = [2, 0xff, 0xff, 0xff, 0xff];
    let not_utf8 = [&[2, 0, 0, 0, 34][..], &[0; 33], &[0xff]].concat();
    let cut_short = [3, 0, 0, 0, 2, 0, 0];
    for garbage in [&too_long[..], &not_utf8, &cut_short] {
        let connection = endpoint.connect(a.node.addr(), SYNC).await.unwrap();
        let (mut send, _receive) = connection.open_bi().await.unwrap();
        send.write_all(&hello).await.unwrap();
        send.write_all(garbage).await.unwrap();
        timeout(PATIENCE, connection.closed()).await.unwrap();
    }
    a.nothing_written().await;

    // It still works for a laptop that behaves.
    endpoint.close().await;
    let peers = vec![a.peer("a")];
    let mut b = Laptop::start(&table, &keys[1], "b", peers).await;
    a.copy("still here");
    assert_eq!(b.written().await.0, "still here");
}

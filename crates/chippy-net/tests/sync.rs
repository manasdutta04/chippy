//! Real connections between nodes on this computer, with fake clipboards.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use chippy_core::{Body, Clip, LocalChange};
use chippy_net::{
    Code, Config, MemoryLookup, Network, Node, NodeEvent, PairError, Peer, PeerStatus, Reach,
    SecretKey, Ticket,
};
use iroh::{Endpoint, endpoint::presets};
use tokio::{
    sync::mpsc::UnboundedReceiver,
    time::{sleep, timeout, timeout_at},
};

const PATIENCE: Duration = Duration::from_secs(20);
const SYNC: &[u8] = b"chippy/sync/1";

const PAIR: &[u8] = b"chippy/pair/1";

struct Laptop {
    node: Node,
    events: UnboundedReceiver<NodeEvent>,
    peers: Vec<PeerStatus>,
    /// How many times `peers` was reported.
    moves: usize,
    history: Vec<Arc<Clip>>,
    changes: u64,
    /// Laptops this one was told it paired with.
    paired: Vec<Peer>,
    locked: bool,
}

impl Laptop {
    async fn start(table: &MemoryLookup, key: &SecretKey, name: &str, peers: Vec<Peer>) -> Self {
        Self::start_with(table, key, name, peers, false).await
    }

    async fn start_with(
        table: &MemoryLookup,
        key: &SecretKey,
        name: &str,
        peers: Vec<Peer>,
        paused: bool,
    ) -> Self {
        let (node, events) = Node::start(Config {
            secret_key: key.clone(),
            name: name.into(),
            peers,
            paused,
            network: Network::Loopback(table.clone()),
        })
        .await
        .unwrap();
        table.set_endpoint_info(node.addr());
        Laptop {
            node,
            events,
            peers: Vec::new(),
            moves: 0,
            history: Vec::new(),
            changes: 0,
            paired: Vec::new(),
            locked: false,
        }
    }

    /// Notes everything that is not a clip.
    fn note(&mut self, event: NodeEvent) -> Option<(String, u64)> {
        match event {
            NodeEvent::Write {
                body: Body::Text(text),
                after,
            } => return Some((text.to_string(), after)),
            NodeEvent::Peers(peers) => {
                self.peers = peers;
                self.moves += 1;
            }
            NodeEvent::History(clips) => self.history = clips,
            NodeEvent::Paired(peer) => self.paired.push(peer),
            NodeEvent::CodeLocked => self.locked = true,
            NodeEvent::Nearby(_) => {}
        }
        None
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
                let event = self.events.recv().await.expect("the node stopped");
                if let Some(written) = self.note(event) {
                    return written;
                }
            }
        };
        timeout(PATIENCE, next).await.expect("nothing arrived")
    }

    async fn nothing_written(&mut self) {
        let end = Instant::now() + Duration::from_millis(400);
        while let Ok(Some(event)) = timeout_at(end.into(), self.events.recv()).await {
            assert!(self.note(event).is_none(), "something was written");
        }
    }

    async fn until(&mut self, ready: impl Fn(&[PeerStatus]) -> bool) {
        self.until_told(|laptop| ready(&laptop.peers)).await;
    }

    async fn until_told(&mut self, ready: impl Fn(&Self) -> bool) {
        let wait = async {
            while !ready(self) {
                let event = self.events.recv().await.expect("the node stopped");
                assert!(self.note(event).is_none(), "something was written");
            }
        };
        timeout(PATIENCE, wait)
            .await
            .expect("the laptops did not get there");
    }

    async fn connected(&mut self) {
        self.until(|peers| peers.iter().any(|peer| peer.reach.is_connected()))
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
    a.until(|peers| !peers[0].reach.is_connected()).await;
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
    // Short enough to fit in a message, and no room for an IP address.
    assert_eq!(ticket.len(), 83);
    for damaged in [
        &ticket[..81],
        &format!("{ticket}aa"),
        "chippy",
        &ticket[6..],
    ] {
        assert!(!Ticket::is_ticket(damaged));
    }
    a.copy(&format!("{ticket}\n"));
    b.nothing_written().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paused_laptop_looks_switched_off_until_it_resumes() {
    let (_, _, mut a, mut b) = pair().await;
    a.node.set_paused(true);
    b.until(|peers| !peers[0].reach.is_connected()).await;
    a.until(|peers| !peers[0].reach.is_connected()).await;
    // The other one keeps trying, and what it copies waits there.
    b.copy("for later");
    a.nothing_written().await;
    sleep(Duration::from_secs(4)).await;
    a.nothing_written().await;
    assert!(!b.peers[0].reach.is_connected());

    a.node.set_paused(false);
    let started = Instant::now();
    assert_eq!(a.written().await.0, "for later");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "resuming is slow"
    );
    a.copy("back again");
    assert_eq!(b.written().await.0, "back again");

    // Resuming what is not paused leaves the connection alone.
    a.node.set_paused(false);
    let moves = b.moves;
    b.nothing_written().await;
    assert_eq!(b.moves, moves, "the connection was dropped");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_laptop_that_went_away_is_connecting_for_a_moment_and_then_offline() {
    let (_, _, mut a, b) = pair().await;
    b.node.close().await;
    a.until(|peers| peers[0].reach == Reach::Connecting).await;
    a.until(|peers| peers[0].reach == Reach::Offline).await;
    // While paused nobody is trying.
    a.node.set_paused(true);
    a.node.set_paused(false);
    a.until(|peers| peers[0].reach == Reach::Connecting).await;
    a.node.set_paused(true);
    a.until(|peers| peers[0].reach == Reach::Offline).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_clip_leaves_the_history_and_can_come_back() {
    let (_, _, mut a, mut b) = pair().await;
    a.copy("one");
    a.copy("two");
    let shown = |laptop: &Laptop| -> Vec<String> {
        let text = |clip: &Arc<Clip>| match &clip.body {
            Body::Text(text) => text.to_string(),
        };
        laptop.history.iter().map(text).collect()
    };
    a.until_told(|a| shown(a) == ["two", "one"]).await;
    assert_eq!(b.written().await.0, "one");
    assert_eq!(b.written().await.0, "two");
    b.until_told(|b| shown(b) == ["two", "one"]).await;
    assert_eq!(b.history[0].origin.0, *a.node.id().as_bytes());

    a.node.remove_clip(a.history[1].key());
    a.until_told(|a| shown(a) == ["two"]).await;
    a.node.undo_remove();
    a.until_told(|a| shown(a) == ["two", "one"]).await;
    b.nothing_written().await;
    assert_eq!(shown(&b), ["two", "one"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_name_reaches_the_other_laptop_and_the_list_can_be_cleared() {
    let (_, _, mut a, mut b) = pair().await;
    a.copy("kept there");
    assert_eq!(b.written().await.0, "kept there");
    a.until_told(|a| a.history.len() == 1).await;

    a.node.rename("  Desk\u{202e} Mac\n ");
    b.until(|peers| peers[0].reach.is_connected() && peers[0].peer.name == "Desk Mac")
        .await;
    a.connected().await;
    a.copy("after the new name");
    assert_eq!(b.written().await.0, "after the new name");

    a.node.clear_history();
    a.until_told(|a| a.history.is_empty()).await;
    b.nothing_written().await;
    assert_eq!(b.history.len(), 2, "the other laptop keeps its own list");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_laptop_can_start_paused_and_still_pair() {
    let table = MemoryLookup::new();
    let key = SecretKey::generate();
    let mut a = Laptop::start_with(&table, &key, "MacBook", vec![], true).await;
    let mut b = Laptop::start(&table, &SecretKey::generate(), "ThinkPad", vec![]).await;
    let code = a.node.show_code();
    b.node.join_with_code(a.node.id(), &code).await.unwrap();
    b.copy("for later");
    a.until_told(|laptop| laptop.paired.len() == 1).await;
    a.nothing_written().await;
    a.node.set_paused(false);
    assert_eq!(a.written().await.0, "for later");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_laptop_is_cut_off() {
    let (_, _, mut a, mut b) = pair().await;
    a.node.remove(b.node.id());
    a.until(<[_]>::is_empty).await;
    b.until(|peers| !peers[0].reach.is_connected()).await;
    a.copy("not for you");
    b.copy("not for you either");
    a.nothing_written().await;
    b.nothing_written().await;
}

async fn strangers<const N: usize>() -> (MemoryLookup, [Laptop; N]) {
    let table = MemoryLookup::new();
    let mut laptops = Vec::new();
    for number in 0..N {
        let name = format!("laptop {number}");
        laptops.push(Laptop::start(&table, &SecretKey::generate(), &name, vec![]).await);
    }
    (table, laptops.try_into().unwrap_or_else(|_| panic!()))
}

fn wrong(code: &Code) -> Code {
    ["AAAA222", "BBBB333"]
        .into_iter()
        .map(|text| text.parse().unwrap())
        .find(|other| other != code)
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_code_pairs_two_laptops_once_and_both_are_told() {
    let (_, [mut a, mut b, c]) = strangers().await;
    let ticket = a.node.offer().await.unwrap();
    let code = a.node.show_code();
    let peer = b.node.join_with_code(a.node.id(), &code).await.unwrap();
    assert_eq!(peer, a.peer("laptop 0"));
    a.connected().await;
    b.connected().await;
    a.until_told(|laptop| !laptop.paired.is_empty()).await;
    b.until_told(|laptop| !laptop.paired.is_empty()).await;
    assert_eq!(a.paired, [b.peer("laptop 1")]);
    assert_eq!(b.paired, [a.peer("laptop 0")]);
    a.copy("over the new connection");
    assert_eq!(b.written().await.0, "over the new connection");

    // Neither the code nor a ticket from before works any more.
    let again = c.node.join_with_code(a.node.id(), &code).await;
    assert!(matches!(again, Err(PairError::Refused)));
    let again = c.node.join(&ticket).await;
    assert!(matches!(again, Err(PairError::Refused)));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_code_stops_working_when_hidden_or_replaced() {
    let (_, [a, b]) = strangers().await;
    let join = async |code: &Code| b.node.join_with_code(a.node.id(), code).await;
    let never_shown = "K7M4QXP".parse().unwrap();
    assert!(matches!(join(&never_shown).await, Err(PairError::Refused)));
    let hidden = a.node.show_code();
    a.node.hide_code();
    assert!(matches!(join(&hidden).await, Err(PairError::Refused)));
    let replaced = a.node.show_code();
    let code = a.node.show_code();
    assert!(matches!(join(&replaced).await, Err(PairError::WrongCode)));
    join(&code).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn three_wrong_tries_end_a_code() {
    let (_, [mut a, b, c]) = strangers().await;
    let code = a.node.show_code();
    let wrong = wrong(&code);
    let a_id = a.node.id();
    // It makes no difference which laptop the tries come from.
    let first = b.node.join_with_code(a_id, &wrong).await;
    assert!(matches!(first, Err(PairError::WrongCode)));
    let second = c.node.join_with_code(a_id, &wrong).await;
    assert!(matches!(second, Err(PairError::WrongCode)));
    assert!(!a.locked);
    let third = b.node.join_with_code(a_id, &wrong).await;
    assert!(matches!(third, Err(PairError::Locked)));
    a.until_told(|laptop| laptop.locked).await;
    let right = b.node.join_with_code(a_id, &code).await;
    assert!(matches!(right, Err(PairError::Refused)));
    assert!(a.paired.is_empty() && a.peers.is_empty());

    // A new code starts again.
    let code = a.node.show_code();
    b.node.join_with_code(a_id, &code).await.unwrap();
}

/// Opening many connections before the first answer must not buy more tries.
#[tokio::test(flavor = "multi_thread")]
async fn tries_at_the_same_moment_all_count() {
    let (_, [mut a, b]) = strangers().await;
    let code = a.node.show_code();
    let wrong = wrong(&code);
    let tries: Vec<_> = (0..20)
        .map(|_| {
            let (node, id, wrong) = (b.node.clone(), a.node.id(), wrong.clone());
            tokio::spawn(async move { node.join_with_code(id, &wrong).await })
        })
        .collect();
    let mut counted = 0;
    for attempt in tries {
        match attempt.await.unwrap() {
            Err(PairError::WrongCode | PairError::Locked) => counted += 1,
            Err(PairError::Refused) => {}
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(counted, 3);
    a.until_told(|laptop| laptop.locked).await;
}

/// A laptop can call itself anything, so someone may type their code into the wrong one.
#[tokio::test(flavor = "multi_thread")]
async fn a_laptop_that_does_not_know_the_code_is_not_added() {
    let table = MemoryLookup::new();
    let key = SecretKey::generate();
    let mut b = Laptop::start(&table, &SecretKey::generate(), "b", vec![]).await;
    let impostor = Endpoint::builder(presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .clear_ip_transports()
        .bind_addr("127.0.0.1:0")
        .unwrap()
        .secret_key(key.clone())
        .alpns(vec![PAIR.to_vec()])
        .bind()
        .await
        .unwrap();
    table.set_endpoint_info(impostor.addr());
    let accepting = tokio::spawn(async move {
        let connection = impostor.accept().await.unwrap().await.unwrap();
        let (mut send, mut receive) = connection.accept_bi().await.unwrap();
        let mut half = [0; 38];
        receive.read_exact(&mut half).await.unwrap();
        // Any valid point will do: its own, marked as coming from the other side.
        half[5] = 0x42;
        send.write_all(&half).await.unwrap();
        let mut confirm = [0; 5 + 32 + 1];
        receive.read_exact(&mut confirm).await.unwrap();
        // It says yes and repeats the proof it was sent.
        send.write_all(&confirm).await.unwrap();
        connection.closed().await;
    });
    let code = "K7M4QXP".parse().unwrap();
    let joined = b.node.join_with_code(key.public(), &code).await;
    assert!(matches!(joined, Err(PairError::WrongCode)), "{joined:?}");
    accepting.await.unwrap();
    b.nothing_written().await;
    assert!(b.paired.is_empty() && b.peers.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn nonsense_while_pairing_costs_no_tries_and_does_no_harm() {
    let (table, [a, b]) = strangers().await;
    let code = a.node.show_code();
    let stranger = raw_endpoint(&table, SecretKey::generate()).await;
    // Marked as coming from the laptop that shows the code.
    let half = [&[6, 0, 0, 0, 33, 0x42][..], &[7; 32]].concat();
    let short = [6, 0, 0, 0, 2, 0x41, 0];
    let confirm_first = [&[7, 0, 0, 0, 33][..], &[0; 33]].concat();
    let too_long = [6, 0xff, 0xff, 0xff, 0xff];
    for nonsense in [&half[..], &short, &confirm_first, &too_long, &half, &short] {
        let connection = stranger.connect(a.node.addr(), PAIR).await.unwrap();
        let (mut send, _receive) = connection.open_bi().await.unwrap();
        send.write_all(nonsense).await.unwrap();
        timeout(PATIENCE, connection.closed()).await.unwrap();
    }
    b.node.join_with_code(a.node.id(), &code).await.unwrap();
}

/// One laptop was removed on the other, and is paired again.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_laptop_can_be_paired_again() {
    let (_, _, mut a, mut b) = pair().await;
    a.node.remove(b.node.id());
    a.until(<[_]>::is_empty).await;
    b.until(|peers| !peers[0].reach.is_connected()).await;
    let code = a.node.show_code();
    b.node.join_with_code(a.node.id(), &code).await.unwrap();
    a.connected().await;
    b.connected().await;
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

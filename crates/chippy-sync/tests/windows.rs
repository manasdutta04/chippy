//! The whole path on Windows: a real clipboard, a real connection, and another laptop. The
//! clipboard belongs to a separate window station, not to the person running the test.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../../chippy-clipboard/tests/station/mod.rs"]
mod station;

use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

use chippy_clipboard::{Clipboard, Event, Sharing};
use chippy_core::{Body, LocalChange};
use chippy_net::{Config, MemoryLookup, Network, Node, NodeEvent, Reach, SecretKey};
use chippy_sync::{Status, Sync};
use tokio::time::timeout;

const PATIENCE: Duration = Duration::from_secs(20);

#[tokio::test(flavor = "multi_thread")]
async fn a_thousand_copies_through_a_real_clipboard() {
    station::leave_the_users_clipboard();
    let table = MemoryLookup::new();
    let config = |name: &str| Config {
        secret_key: SecretKey::generate(),
        name: name.into(),
        peers: vec![],
        network: Network::Loopback(table.clone()),
    };

    // The other laptop.
    let (far, mut far_events) = Node::start(config("far")).await.unwrap();
    table.set_endpoint_info(far.addr());

    // This laptop, and an app on it that copies and pastes.
    let (status, statuses) = mpsc::channel();
    let near = Sync::start(config("near"), move |change| {
        let _ = status.send(change);
    })
    .await
    .unwrap();
    let (seen, pastes) = mpsc::channel();
    let app = Clipboard::watch(move |event| {
        if let Event::Changed(LocalChange::Copied(Body::Text(text))) = event {
            let _ = seen.send(text.to_string());
        }
    })
    .unwrap();

    // Pair through the clipboard, the way a person would.
    let ticket = far.offer().await.unwrap();
    app.write(ticket.to_string(), Sharing::ThisLaptop).unwrap();
    assert_eq!(near.pair_with_copied_ticket().await.unwrap().name, "far");
    tokio::task::block_in_place(|| {
        loop {
            let change = statuses.recv_timeout(PATIENCE).expect("never connected");
            if matches!(change, Status::Peers(peers) if peers.iter().any(|peer| peer.reach == Reach::Direct))
            {
                break;
            }
        }
    });

    let mut slowest = Duration::ZERO;
    for number in 0..1000 {
        let text = format!("copy {number}");
        let started = Instant::now();
        if number % 2 == 0 {
            app.write(text.clone(), Sharing::ThisLaptop).unwrap();
            let arrived = async {
                loop {
                    if let NodeEvent::Write { body, .. } = far_events.recv().await.unwrap() {
                        break body;
                    }
                }
            };
            let body = timeout(PATIENCE, arrived).await.expect("a copy got lost");
            assert_eq!(body, Body::Text(text.into()));
        } else {
            far.clipboard_changed(LocalChange::Copied(Body::Text(text.as_str().into())));
            let pasted = tokio::task::block_in_place(|| pastes.recv_timeout(PATIENCE));
            assert_eq!(pasted.expect("a copy got lost"), text);
        }
        slowest = slowest.max(started.elapsed());
    }
    println!("slowest of 1,000 copies: {slowest:?}");

    // An echo would arrive here.
    let extra = timeout(Duration::from_millis(500), async {
        loop {
            if let NodeEvent::Write { .. } = far_events.recv().await.unwrap() {
                break;
            }
        }
    });
    assert!(extra.await.is_err(), "a received clip was sent back");
    near.close().await;
    far.close().await;
}

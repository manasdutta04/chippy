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
use chippy_core::{App, Body, Clip, HISTORY_LIMIT, LocalChange, MAX_TEXT_BYTES, Rules};
use chippy_net::{Config, MemoryLookup, Network, Node, NodeEvent, Reach, SecretKey};
use chippy_sync::{Status, Sync};
use tokio::{sync::mpsc::UnboundedReceiver, time::timeout};

const PATIENCE: Duration = Duration::from_secs(20);

#[tokio::test(flavor = "multi_thread")]
async fn a_thousand_copies_through_a_real_clipboard() {
    station::leave_the_users_clipboard();
    let table = MemoryLookup::new();
    let config = |name: &str| Config {
        secret_key: SecretKey::generate(),
        name: name.into(),
        peers: vec![],
        paused: false,
        network: Network::Loopback(table.clone()),
    };

    // The other laptop.
    let (far, mut far_events) = Node::start(config("far")).await.unwrap();
    table.set_endpoint_info(far.addr());

    // This laptop, and an app on it that copies and pastes.
    let (status, statuses) = mpsc::channel();
    let near = Sync::start(config("near"), Rules::default(), move |change| {
        let _ = status.send(change);
    })
    .await
    .unwrap();
    let (seen, pastes) = mpsc::channel();
    let app = Clipboard::watch(Rules::default(), move |event| {
        if let Event::Changed {
            change: LocalChange::Copied(Body::Text(text)),
            ..
        } = event
        {
            let _ = seen.send(text.to_string());
        }
    })
    .unwrap();

    let code = far.show_code();
    let peer = near.join_with_code(far.id(), &code).await.unwrap();
    assert_eq!(peer.name, "far");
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
    a_clip_from_the_history_can_be_used_again(&near, &app, &statuses, &mut far_events).await;
    what_the_user_keeps_private_never_leaves(&near, &app, &statuses, &far, &mut far_events).await;
    near.close().await;
    far.close().await;
}

async fn a_clip_from_the_history_can_be_used_again(
    near: &Sync,
    app: &Clipboard,
    statuses: &mpsc::Receiver<Status>,
    far_events: &mut UnboundedReceiver<NodeEvent>,
) {
    let history = || {
        let mut last = Vec::new();
        while let Ok(status) = statuses.recv_timeout(Duration::from_millis(300)) {
            if let Status::History(clips) = status {
                last = clips;
            }
        }
        last
    };
    let before = history();
    assert_eq!(before.len(), HISTORY_LIMIT);
    let text = |clip: &Clip| {
        let Body::Text(text) = &clip.body;
        text.to_string()
    };

    near.choose(&before[3]).unwrap();
    assert_eq!(app.read().unwrap(), Some(text(&before[3])));
    let arrived = async {
        loop {
            if let NodeEvent::Write { body, .. } = far_events.recv().await.unwrap() {
                break body;
            }
        }
    };
    let body = timeout(PATIENCE, arrived).await.expect("the choice stayed");
    assert_eq!(body, before[3].body);
    let after = history();
    assert_eq!(after.len(), HISTORY_LIMIT, "it moved up, with no duplicate");
    assert_eq!(text(&after[0]), text(&before[3]));

    near.remove_clip(after[1].key());
    let shorter = history();
    assert_eq!(shorter.len(), HISTORY_LIMIT - 1);
    near.undo_remove();
    assert_eq!(text(&history()[1]), text(&after[1]));
}

async fn what_the_user_keeps_private_never_leaves(
    near: &Sync,
    app: &Clipboard,
    statuses: &mpsc::Receiver<Status>,
    far: &Node,
    far_events: &mut UnboundedReceiver<NodeEvent>,
) {
    let copy = |text: &str| app.write(text.into(), Sharing::ThisLaptop).unwrap();
    let last_copy = || {
        let mut last: Option<(Option<App>, bool)> = None;
        while let Ok(status) = statuses.recv_timeout(Duration::from_millis(300)) {
            if let Status::Copied { from, too_large } = status {
                last = Some((from, too_large));
            }
        }
        last.expect("no copy was noticed")
    };
    copy(&"x".repeat(MAX_TEXT_BYTES + 1));
    let (from, too_large) = last_copy();
    assert!(too_large);

    // Everything below comes from this one program.
    let mut rules = Rules::default();
    rules.set_ignored(&from.expect("the app should be known"), true);
    near.set_rules(rules).unwrap();
    copy("from an ignored app");
    assert!(!last_copy().1);

    let mut paused = Rules::default();
    paused.paused = true;
    near.set_rules(paused).unwrap();
    copy("while paused");
    // Waits a moment too, so there is no doubt about which copy is newer.
    last_copy();
    far.clipboard_changed(LocalChange::Copied(Body::Text("for later".into())));

    near.set_rules(Rules::default()).unwrap();
    // What the other laptop copied in the meantime arrives, and is newer than the copy here.
    let deadline = Instant::now() + PATIENCE;
    while app.read().unwrap().as_deref() != Some("for later") {
        assert!(Instant::now() < deadline, "resuming brought nothing");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    copy("after resuming");
    let next = async {
        loop {
            if let NodeEvent::Write { body, .. } = far_events.recv().await.unwrap() {
                break body;
            }
        }
    };
    let body = timeout(PATIENCE, next)
        .await
        .expect("resuming sent nothing");
    assert_eq!(
        body,
        Body::Text("after resuming".into()),
        "a private copy got out"
    );
}

//! What ends up in the log. Kept apart from the other tests, because the log belongs to the
//! whole process.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    io::{self, Write},
    sync::{Arc, Mutex},
    time::Duration,
};

use chippy_core::{Body, LocalChange};
use chippy_net::{Config, MemoryLookup, Network, Node, NodeEvent, SecretKey, Ticket};
use tokio::{sync::mpsc::UnboundedReceiver, time::timeout};

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<u8>>>);

impl Write for Log {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

async fn until(
    events: &mut UnboundedReceiver<NodeEvent>,
    mut wanted: impl FnMut(&NodeEvent) -> bool,
) {
    let wait = async { while !wanted(&events.recv().await.expect("the node stopped")) {} };
    timeout(Duration::from_secs(20), wait)
        .await
        .expect("it did not happen");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_log_says_what_happened_but_not_what_was_copied_or_by_whom() {
    let log = Log::default();
    let writer = log.clone();
    // More than the app itself ever writes down.
    tracing_subscriber::fmt()
        .with_env_filter("off,chippy_core=trace,chippy_net=trace")
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .init();

    let table = MemoryLookup::new();
    let start = async |name: &str| {
        let secret_key = SecretKey::generate();
        let (node, events) = Node::start(Config {
            secret_key: secret_key.clone(),
            name: name.into(),
            peers: vec![],
            paused: false,
            network: Network::Loopback(table.clone()),
        })
        .await
        .unwrap();
        table.set_endpoint_info(node.addr());
        (node, events, secret_key)
    };
    let (near, _near_events, near_key) = start("Quagga").await;
    let (far, mut far_events, far_key) = start("Okapi").await;

    let used = near.show_code();
    let shown = near.show_code();
    far.join_with_code(near.id(), &used).await.unwrap_err();
    far.join_with_code(near.id(), &shown).await.unwrap();
    near.clipboard_changed(LocalChange::Copied(Body::Text("the plover flies".into())));
    until(&mut far_events, |event| {
        matches!(event, NodeEvent::Write { .. })
    })
    .await;
    near.set_paused(true);
    near.set_paused(false);
    near.remove(far.id());
    let ticket: Ticket = near.offer().await.unwrap();
    far.join(&ticket).await.unwrap();
    near.close().await;
    far.close().await;

    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    for expected in ["paired", "connected", "received a clip", "refused to pair"] {
        assert!(log.contains(expected), "nothing about: {expected}");
    }
    let hex = |bytes: &[u8]| -> String { bytes.iter().map(|byte| format!("{byte:02x}")).collect() };
    let log = log.to_lowercase();
    for private in [
        "plover".to_owned(),
        "quagga".to_owned(),
        "okapi".to_owned(),
        "127.0.0.1".to_owned(),
        used.to_string().to_lowercase(),
        shown.to_string().to_lowercase(),
        ticket.to_string()[6..20].to_owned(),
        hex(&near.id().as_bytes()[..4]),
        hex(&far.id().as_bytes()[..4]),
        hex(&near_key.to_bytes()[..4]),
        hex(&far_key.to_bytes()[..4]),
    ] {
        assert!(!log.contains(&private), "the log has something private");
    }
}

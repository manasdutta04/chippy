//! Runs against a real Windows clipboard, but not the user's. A window station has its own
//! clipboard, so the test moves its process to another one first.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod station;

use std::{
    cell::Cell,
    sync::mpsc::{self, Receiver},
    time::Duration,
};

use chippy_clipboard::{Clipboard, Event, Sharing};
use chippy_core::{Body, LocalChange, MAX_TEXT_BYTES};

struct App {
    clipboard: Clipboard,
    events: Receiver<Event>,
    reported: Cell<u64>,
}

impl App {
    fn start() -> Self {
        let (sender, events) = mpsc::channel();
        let clipboard = Clipboard::watch(move |event| {
            let _ = sender.send(event);
        })
        .expect("the clipboard should start");
        App {
            clipboard,
            events,
            reported: Cell::new(0),
        }
    }

    fn next(&self) -> Option<Option<String>> {
        let event = self.events.recv_timeout(Duration::from_millis(500)).ok()?;
        self.reported.set(self.reported.get() + 1);
        match event {
            Event::Changed(LocalChange::Copied(Body::Text(text))) => Some(Some(text.to_string())),
            Event::Changed(LocalChange::Other) => Some(None),
            Event::Blocked(_) => panic!("Windows never blocks the clipboard"),
        }
    }
}

/// One test, because the window station belongs to the whole process.
#[test]
fn windows_clipboard() {
    station::leave_the_users_clipboard();
    let chippy = App::start();
    let other = App::start();
    let write = |app: &App, text: &str, sharing| app.clipboard.write(text.into(), sharing).unwrap();

    // Text arrives exactly, and an app never hears about its own write.
    for text in [
        "plain",
        "  tabs\there\r\nand\nmixed\rendings  \n",
        "नमस्ते বাংলা 👩‍👩‍👧 שלום",
    ] {
        write(&other, text, Sharing::ThisLaptop);
        assert_eq!(chippy.next(), Some(Some(text.into())));
        assert_eq!(chippy.clipboard.read().unwrap().as_deref(), Some(text));
        assert_eq!(other.next(), None, "an app saw its own write");
    }

    // Content marked private is noticed, but its text is not reported.
    write(&other, "secret", Sharing::Private);
    assert_eq!(chippy.next(), Some(None));

    // The limit is in bytes of UTF-8.
    write(&other, &"x".repeat(MAX_TEXT_BYTES), Sharing::ThisLaptop);
    assert_eq!(
        chippy.next().flatten().map(|text| text.len()),
        Some(MAX_TEXT_BYTES)
    );
    write(&other, &"x".repeat(MAX_TEXT_BYTES + 1), Sharing::ThisLaptop);
    assert_eq!(chippy.next(), Some(None));

    // A received clip never replaces something that was copied here in the meantime.
    write(&other, "local", Sharing::ThisLaptop);
    assert_eq!(chippy.next(), Some(Some("local".into())));
    let reported = chippy.reported.get();
    let receive = |after| {
        let text = "received".to_owned();
        chippy.clipboard.write_received(text, after).unwrap()
    };
    assert!(!receive(reported - 1));
    assert_eq!(chippy.clipboard.read().unwrap().as_deref(), Some("local"));
    assert!(receive(reported));
    assert!(
        receive(reported),
        "our own write must not count as a local copy"
    );
    assert_eq!(
        chippy.clipboard.read().unwrap().as_deref(),
        Some("received")
    );
    while other.next().is_some() {}

    // Nothing is missed when copies follow each other quickly.
    for number in 0..1000 {
        let text = format!("copy {number}");
        write(&other, &text, Sharing::ThisLaptop);
        assert_eq!(chippy.next(), Some(Some(text)));
    }
}

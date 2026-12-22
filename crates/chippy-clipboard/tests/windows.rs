//! Runs against a real Windows clipboard, but not the user's. A window station has its own
//! clipboard, so the test moves its process to another one first.
#![cfg(windows)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod raw;
mod station;

use std::{
    cell::{Cell, RefCell},
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};

use chippy_clipboard::{Clipboard, Event, Sharing};
use chippy_core::{App, Body, LocalChange, MAX_TEXT_BYTES, Rules};

struct Laptop {
    clipboard: Clipboard,
    events: Receiver<Event>,
    reported: Cell<u64>,
    from: RefCell<Option<App>>,
}

#[derive(Debug, PartialEq)]
enum Seen {
    Chosen(Option<String>),
    Text(String),
    TooLarge,
    LeftAlone,
    Nothing,
}

fn text(text: &str) -> Seen {
    Seen::Text(text.into())
}

impl Laptop {
    fn start() -> Self {
        let (sender, events) = mpsc::channel();
        let clipboard = Clipboard::watch(Rules::default(), move |event| {
            let _ = sender.send(event);
        })
        .expect("the clipboard should start");
        Laptop {
            clipboard,
            events,
            reported: Cell::new(0),
            from: RefCell::new(None),
        }
    }

    fn next(&self) -> Seen {
        let (change, from) = loop {
            match self.events.recv_timeout(Duration::from_millis(500)) {
                Ok(Event::Changed { change, from }) => break (change, from),
                Ok(Event::Chosen(change)) => {
                    self.reported.set(self.reported.get() + 1);
                    return Seen::Chosen(match change {
                        LocalChange::Copied(Body::Text(text)) => Some(text.to_string()),
                        _ => None,
                    });
                }
                Ok(Event::Received) => {}
                Ok(Event::Blocked(_)) => panic!("Windows never blocks the clipboard"),
                Err(_) => return Seen::Nothing,
            }
        };
        self.reported.set(self.reported.get() + 1);
        self.from.replace(from);
        match change {
            LocalChange::Copied(Body::Text(text)) => Seen::Text(text.to_string()),
            LocalChange::TooLarge => Seen::TooLarge,
            LocalChange::Other => Seen::LeftAlone,
        }
    }

    fn copy(&self, text: &str) {
        let text = text.to_owned();
        self.clipboard.write(text, Sharing::ThisLaptop).unwrap();
    }

    fn set_rules(&self, rules: &Rules) {
        self.clipboard.set_rules(rules.clone()).unwrap();
    }
}

/// One test, because the window station belongs to the whole process.
#[test]
fn windows_clipboard() {
    station::leave_the_users_clipboard();
    let chippy = Laptop::start();
    let other = Laptop::start();
    text_arrives_exactly(&chippy, &other);
    private_content_is_left_alone(&chippy, &other);
    received_clips_stay_out_of_the_cloud(&chippy);
    text_over_the_limit_is_noticed_but_not_read(&chippy, &other);
    a_received_clip_never_replaces_a_newer_copy(&chippy, &other);
    ignored_apps_are_left_alone(&chippy, &other);
    copies_count_under_the_rules_they_were_made_under(&chippy, &other);
    choosing_a_clip_counts_as_copying_it(&chippy, &other);
    a_locked_clipboard_is_tried_again(&chippy);
    a_copy_in_two_steps_is_left_to_finish(&chippy);
    nothing_is_missed_when_copies_follow_quickly(&chippy, &other);
}

fn text_arrives_exactly(chippy: &Laptop, other: &Laptop) {
    for value in [
        "plain",
        "  tabs\there\r\nand\nmixed\rendings  \n",
        "नमस्ते বাংলা 👩‍👩‍👧 שלום",
    ] {
        other.copy(value);
        assert_eq!(chippy.next(), text(value));
        assert_eq!(chippy.clipboard.read().unwrap().as_deref(), Some(value));
        assert_eq!(other.next(), Seen::Nothing, "an app saw its own write");
    }
}

fn private_content_is_left_alone(chippy: &Laptop, other: &Laptop) {
    let write = |sharing| other.clipboard.write("secret".into(), sharing).unwrap();
    write(Sharing::Private);
    assert_eq!(chippy.next(), Seen::LeftAlone);

    // Each marker on its own, the way different apps set them.
    let (exclude, history) = (
        "ExcludeClipboardContentFromMonitorProcessing",
        "CanIncludeInClipboardHistory",
    );
    for (marker, value, expected) in [
        (exclude, &[1u8, 0, 0, 0][..], Seen::LeftAlone),
        (exclude, &[0], Seen::LeftAlone),
        (history, &[0, 0, 0, 0], Seen::LeftAlone),
        (history, &[1], Seen::LeftAlone),
        (history, &[1, 0, 0, 0], text("content")),
    ] {
        raw::copy("content", &[(marker, value)]);
        assert_eq!(chippy.next(), expected, "{marker} {value:?}");
    }
    while other.next() != Seen::Nothing {}
}

fn received_clips_stay_out_of_the_cloud(chippy: &Laptop) {
    let received = "received".to_owned();
    let reported = chippy.reported.get();
    assert!(chippy.clipboard.write_received(received, reported).unwrap());
    assert_eq!(
        raw::read("CanUploadToCloudClipboard").as_deref(),
        Some(&[0; 4][..])
    );
    assert_eq!(raw::read("CanIncludeInClipboardHistory"), None);
}

fn text_over_the_limit_is_noticed_but_not_read(chippy: &Laptop, other: &Laptop) {
    // The limit is in bytes of UTF-8.
    let largest = "x".repeat(MAX_TEXT_BYTES);
    other.copy(&largest);
    assert_eq!(chippy.next(), text(&largest));
    for value in [
        "x".repeat(MAX_TEXT_BYTES + 1),
        "é".repeat(MAX_TEXT_BYTES / 2 + 1),
        "😀".repeat(MAX_TEXT_BYTES),
    ] {
        other.copy(&value);
        assert_eq!(chippy.next(), Seen::TooLarge);
    }
}

fn a_received_clip_never_replaces_a_newer_copy(chippy: &Laptop, other: &Laptop) {
    other.copy("local");
    assert_eq!(chippy.next(), text("local"));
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
    while other.next() != Seen::Nothing {}
}

fn ignored_apps_are_left_alone(chippy: &Laptop, other: &Laptop) {
    other.copy("from this program");
    assert_eq!(chippy.next(), text("from this program"));
    let app = chippy.from.take().expect("the app should be known");
    let program = std::env::current_exe().unwrap();
    let file = program.file_name().unwrap().to_string_lossy();
    assert_eq!(app.id(), file.to_lowercase());

    let mut rules = Rules::default();
    rules.set_ignored(&app, true);
    chippy.set_rules(&rules);
    other.copy("secret");
    assert_eq!(chippy.next(), Seen::LeftAlone);
    // It is still named, so that the user can change their mind.
    assert_eq!(chippy.from.take().as_ref(), Some(&app));

    chippy.set_rules(&Rules::default());
    other.copy("no longer secret");
    assert_eq!(chippy.next(), text("no longer secret"));
}

fn copies_count_under_the_rules_they_were_made_under(chippy: &Laptop, other: &Laptop) {
    let mut paused = Rules::default();
    paused.paused = true;
    // Often enough to catch Chippy before it has looked at the copy.
    for round in 0..200 {
        other.copy("before");
        chippy.set_rules(&paused);
        other.copy("during");
        chippy.set_rules(&Rules::default());
        assert_eq!(chippy.next(), text("before"), "round {round}");
        assert_eq!(chippy.next(), Seen::LeftAlone, "round {round}");
    }
    other.copy("after");
    assert_eq!(chippy.next(), text("after"));

    // A clip that was on its way when sync was paused does not land either.
    chippy.set_rules(&paused);
    let received = "received".to_owned();
    let reported = chippy.reported.get();
    assert!(!chippy.clipboard.write_received(received, reported).unwrap());
    assert_eq!(chippy.clipboard.read().unwrap().as_deref(), Some("after"));
    chippy.set_rules(&Rules::default());
}

fn choosing_a_clip_counts_as_copying_it(chippy: &Laptop, other: &Laptop) {
    let value = "  chosen\r\n\t";
    other.copy("just before");
    chippy.clipboard.choose(value.into()).unwrap();
    assert_eq!(chippy.next(), text("just before"), "a copy was skipped");
    let after = chippy.reported.get();
    // Picked before the choice was reported, so it is older than that.
    let is_written = chippy.clipboard.write_received("received".into(), after);
    assert!(!is_written.unwrap(), "the choice was replaced");
    assert_eq!(chippy.next(), Seen::Chosen(Some(value.into())));
    assert_eq!(
        chippy.next(),
        Seen::Nothing,
        "the choice was seen as another copy"
    );
    assert_eq!(other.next(), text(value), "other apps get it exactly");

    let mut paused = Rules::default();
    paused.paused = true;
    chippy.set_rules(&paused);
    chippy.clipboard.choose("while paused".into()).unwrap();
    assert_eq!(chippy.next(), Seen::Chosen(None), "it must stay here");
    assert_eq!(other.next(), text("while paused"));
    chippy.set_rules(&Rules::default());
}

fn a_locked_clipboard_is_tried_again(chippy: &Laptop) {
    let holder = thread::spawn(|| raw::copy_and_hold("held", Duration::from_millis(120)));
    assert_eq!(chippy.next(), text("held"));
    holder.join().unwrap();
}

/// Chippy used to read the moment the clipboard changed. Programs written in .NET then said
/// "Requested Clipboard operation did not succeed", and what they copied was lost.
fn a_copy_in_two_steps_is_left_to_finish(chippy: &Laptop) {
    for number in 0..20 {
        let value = format!("in two steps {number}");
        let copying = value.clone();
        let app = thread::spawn(move || raw::copy_in_two_steps(&copying));
        assert!(app.join().unwrap(), "the app could not finish its copy");
        assert_eq!(chippy.next(), text(&value));
    }
}

fn nothing_is_missed_when_copies_follow_quickly(chippy: &Laptop, other: &Laptop) {
    while other.next() != Seen::Nothing {}
    // Each one is given a moment to settle, so this takes a while.
    for number in 0..200 {
        let value = format!("copy {number}");
        other.copy(&value);
        assert_eq!(chippy.next(), text(&value));
    }
}

//! The sync rules, tested with a fake clock, fake clipboards and a fake network.

#![allow(clippy::unwrap_used)]

use std::{collections::BTreeMap, time::Duration};

use chippy_core::{
    Action, Body, Clip, ClipId, Engine, LaptopId, LocalChange, MAX_TEXT_BYTES, Time,
};
use proptest::prelude::*;

const A: LaptopId = LaptopId([1; 32]);
const B: LaptopId = LaptopId([2; 32]);

fn text(value: &str) -> Body {
    Body::Text(value.into())
}

fn at(ms: u64) -> Time {
    // Start late, so ages never reach back before the start of the clock.
    Time(Duration::from_millis(10_000_000 + ms))
}

/// Two laptops and the network between them. `offset` makes B's clock disagree with A's.
struct World {
    now: u64,
    offset: u64,
    latency: u64,
    linked: bool,
    laptops: BTreeMap<LaptopId, Laptop>,
    /// Arrival time, sender, receiver, message.
    wire: Vec<(u64, LaptopId, LaptopId, Message)>,
    writes: usize,
    sent: usize,
}

struct Laptop {
    engine: Engine,
    clipboard: Option<Body>,
}

#[derive(Clone)]
enum Message {
    Clip {
        id: ClipId,
        age: Duration,
        order: u64,
        body: Body,
    },
    Ack(ClipId),
}

impl World {
    fn new(latency: u64) -> Self {
        let laptop = |me, other, session| {
            let mut engine = Engine::new(me, session);
            engine.add_peer(other);
            Laptop {
                engine,
                clipboard: None,
            }
        };
        let mut world = World {
            now: 0,
            offset: 7_777_777,
            latency,
            linked: false,
            laptops: BTreeMap::from([(A, laptop(A, B, 11)), (B, laptop(B, A, 22))]),
            wire: Vec::new(),
            writes: 0,
            sent: 0,
        };
        world.link();
        world
    }

    fn clock(&self, laptop: LaptopId) -> Time {
        at(self.now + if laptop == B { self.offset } else { 0 })
    }

    fn laptop(&mut self, id: LaptopId) -> &mut Laptop {
        self.laptops.get_mut(&id).unwrap()
    }

    fn run(&mut self, id: LaptopId, actions: Vec<Action>) {
        for action in actions {
            match action {
                Action::Send { to, clip } => {
                    self.sent += 1;
                    let message = Message::Clip {
                        id: clip.id,
                        age: self.clock(id).since(clip.copied_at),
                        order: clip.order,
                        body: clip.body.clone(),
                    };
                    self.wire.push((self.now + self.latency, id, to, message));
                }
                Action::WriteClipboard(body) => {
                    self.writes += 1;
                    self.laptop(id).clipboard = Some(body.clone());
                    // The OS reports our own write back to us.
                    let now = self.clock(id);
                    let echo = self
                        .laptop(id)
                        .engine
                        .local_change(now, LocalChange::Copied(body));
                    assert!(echo.is_empty(), "an echo was sent");
                }
            }
        }
    }

    fn copy(&mut self, id: LaptopId, value: &str) {
        self.laptop(id).clipboard = Some(text(value));
        let now = self.clock(id);
        let actions = self
            .laptop(id)
            .engine
            .local_change(now, LocalChange::Copied(text(value)));
        self.run(id, actions);
    }

    fn link(&mut self) {
        self.linked = true;
        for id in [A, B] {
            let other = if id == A { B } else { A };
            let actions = self.laptop(id).engine.connected(other);
            self.run(id, actions);
        }
    }

    /// Drops the connection and everything in transit.
    fn unlink(&mut self) {
        self.linked = false;
        self.wire.clear();
        self.laptop(A).engine.disconnected(B);
        self.laptop(B).engine.disconnected(A);
    }

    fn advance(&mut self, ms: u64) {
        let end = self.now + ms;
        // Messages on one connection arrive in the order they were sent.
        while let Some(index) = self.wire.iter().position(|(due, ..)| *due <= end) {
            let (due, from, to, message) = self.wire.remove(index);
            self.now = self.now.max(due);
            match message {
                Message::Ack(id) => self.laptop(to).engine.acknowledged(from, id),
                Message::Clip {
                    id,
                    age,
                    order,
                    body,
                } => {
                    let now = self.clock(to);
                    let clip = Clip {
                        id,
                        origin: from,
                        copied_at: now.minus(age + Duration::from_millis(self.latency)),
                        order,
                        body,
                    };
                    let actions = self.laptop(to).engine.received(now, clip);
                    self.run(to, actions);
                    self.wire
                        .push((self.now + self.latency, to, from, Message::Ack(id)));
                }
            }
        }
        self.now = end;
    }

    fn clipboard(&mut self, id: LaptopId) -> Option<String> {
        self.laptop(id)
            .clipboard
            .clone()
            .map(|Body::Text(text)| text.to_string())
    }

    fn history(&mut self, id: LaptopId) -> Vec<String> {
        let history = self.laptop(id).engine.history();
        history
            .iter()
            .map(|clip| match &clip.body {
                Body::Text(text) => text.to_string(),
            })
            .collect()
    }
}

#[test]
fn a_copy_reaches_the_other_laptop_exactly() {
    let mut world = World::new(20);
    let value = "  tabs\there\r\nनमस्ते বাংলা 👩‍👩‍👧 trailing  \n";
    world.copy(A, value);
    world.advance(100);
    assert_eq!(world.clipboard(B).as_deref(), Some(value));
    assert_eq!((world.sent, world.writes), (1, 1));
}

#[test]
fn a_thousand_copies_make_no_echoes() {
    let mut world = World::new(15);
    for number in 0..1000 {
        let from = if number % 2 == 0 { A } else { B };
        world.copy(from, &format!("copy {number}"));
        world.advance(200);
        assert_eq!(world.clipboard(A), world.clipboard(B));
    }
    assert_eq!((world.sent, world.writes), (1000, 1000));
}

#[test]
fn a_late_clip_does_not_replace_a_newer_local_copy() {
    let mut world = World::new(500);
    world.copy(B, "older");
    world.advance(300);
    world.copy(A, "newer");
    world.advance(2_000);
    assert_eq!(world.clipboard(A).as_deref(), Some("newer"));
    assert_eq!(world.clipboard(B).as_deref(), Some("newer"));
    assert_eq!(world.history(A), ["newer", "older"]);
    assert_eq!(world.history(B), ["newer", "older"]);
}

#[test]
fn what_stays_here_is_not_sent_and_not_replaced_by_something_older() {
    for change in [LocalChange::Other, LocalChange::TooLarge] {
        let mut world = World::new(500);
        world.copy(B, "older");
        world.advance(300);
        let now = world.clock(A);
        let actions = world.laptop(A).engine.local_change(now, change);
        assert!(actions.is_empty());
        let writes = world.writes;
        world.advance(2_000);
        assert_eq!(world.writes, writes);
    }
}

#[test]
fn simultaneous_copies_settle_on_one_winner() {
    for gap in [0, 5, 40] {
        let mut world = World::new(80);
        world.copy(A, "from a");
        world.advance(gap);
        world.copy(B, "from b");
        world.advance(1_000);
        assert_eq!(world.clipboard(A), world.clipboard(B), "gap {gap}");
    }
}

#[test]
fn a_reply_wins_however_quickly_it_follows() {
    for (first, second) in [(A, B), (B, A)] {
        let mut world = World::new(5);
        world.copy(first, "question");
        world.advance(5);
        world.copy(second, "answer");
        world.advance(100);
        assert_eq!(world.clipboard(A).as_deref(), Some("answer"));
        assert_eq!(world.clipboard(B).as_deref(), Some("answer"));
    }
}

#[test]
fn copying_the_same_text_again_moves_it_to_the_top() {
    let mut world = World::new(10);
    for value in ["one", "two", "one"] {
        world.copy(A, value);
        world.advance(5_000);
    }
    assert_eq!(world.history(A), ["one", "two"]);
    assert_eq!(world.history(B), ["one", "two"]);
    assert_eq!(world.clipboard(B).as_deref(), Some("one"));
}

#[test]
fn a_removed_clip_is_gone_and_never_sent_unless_that_is_undone() {
    let mut world = World::new(5);
    world.unlink();
    world.copy(A, "one");
    world.copy(A, "two");
    let key = world.laptop(A).engine.history()[1].key();
    let now = world.clock(A);
    world.laptop(A).engine.remove_clip(now, key);
    assert_eq!(world.history(A), ["two"]);

    // Undone in time, it is back in its place and still on its way.
    let actions = world.laptop(A).engine.undo_remove(now);
    assert!(actions.is_empty(), "the other laptop is offline");
    assert_eq!(world.history(A), ["two", "one"]);

    world.laptop(A).engine.remove_clip(now, key);
    world.now += 11_000;
    let now = world.clock(A);
    assert!(world.laptop(A).engine.undo_remove(now).is_empty());
    world.link();
    world.advance(100);
    assert_eq!(world.history(A), ["two"]);
    assert_eq!(world.history(B), ["two"]);

    // What the other laptop has already stays there, and undoing does not send it again.
    let key = world.laptop(A).engine.history()[0].key();
    let now = world.clock(A);
    world.laptop(A).engine.remove_clip(now, key);
    assert_eq!(world.history(B), ["two"]);
    assert!(world.laptop(A).engine.undo_remove(now).is_empty());
    assert_eq!(world.history(A), ["two"]);
}

#[test]
fn missed_clips_arrive_after_reconnecting_with_one_clipboard_write() {
    let mut world = World::new(10);
    world.unlink();
    for number in 1..=8 {
        world.copy(A, &format!("missed {number}"));
        world.advance(1_000);
    }
    world.link();
    world.advance(100);
    assert_eq!(world.clipboard(B).as_deref(), Some("missed 8"));
    assert_eq!(world.writes, 1);
    assert_eq!(world.history(B).len(), 6);
    assert_eq!(
        world.history(B).last().map(String::as_str),
        Some("missed 3")
    );
}

#[test]
fn repeated_copies_do_not_push_out_other_missed_clips() {
    let mut world = World::new(10);
    world.unlink();
    for value in ["one", "two", "three", "two", "three", "two", "three", "two"] {
        world.copy(A, value);
        world.advance(1_000);
    }
    world.link();
    world.advance(100);
    assert_eq!(world.history(B), ["two", "three", "one"]);
}

#[test]
fn a_missed_clip_older_than_two_minutes_only_joins_history() {
    let mut world = World::new(10);
    world.unlink();
    world.copy(A, "old news");
    world.advance(121_000);
    world.link();
    world.advance(100);
    assert_eq!(world.history(B), ["old news"]);
    assert_eq!(world.clipboard(B), None);
}

#[test]
fn a_clip_lost_with_the_connection_is_sent_again_once() {
    let mut world = World::new(50);
    world.copy(A, "in transit");
    world.advance(10);
    world.unlink();
    world.link();
    world.advance(500);
    assert_eq!(world.clipboard(B).as_deref(), Some("in transit"));
    // Everything is acknowledged now, so another reconnect sends nothing.
    let sent = world.sent;
    world.unlink();
    world.link();
    assert_eq!(world.sent, sent);
}

#[test]
fn a_clip_that_arrives_twice_is_handled_once() {
    let mut engine = Engine::new(A, 1);
    engine.add_peer(B);
    let clip = Clip {
        id: ClipId {
            session: 2,
            number: 1,
        },
        origin: B,
        copied_at: at(0),
        order: 1,
        body: text("twice"),
    };
    assert_eq!(engine.received(at(5), clip.clone()).len(), 1);
    engine.local_change(at(3_000), LocalChange::Copied(text("local")));
    assert!(engine.received(at(3_100), clip).is_empty());
}

#[test]
fn laptops_that_are_not_paired_are_ignored() {
    let mut engine = Engine::new(A, 1);
    let clip = Clip {
        id: ClipId {
            session: 2,
            number: 1,
        },
        origin: B,
        copied_at: at(0),
        order: 1,
        body: text("hello"),
    };
    assert!(engine.received(at(5), clip).is_empty());
    assert!(engine.history().is_empty());
}

#[test]
fn clearing_the_list_forgets_everything_here_and_sends_nothing_late() {
    let mut world = World::new(5);
    world.copy(A, "delivered");
    world.advance(20);
    world.unlink();
    world.copy(A, "waiting");
    world.laptop(A).engine.clear_history();
    assert!(world.history(A).is_empty());
    let now = world.clock(A);
    assert!(world.laptop(A).engine.undo_remove(now).is_empty());
    world.link();
    world.advance(100);
    assert_eq!(world.history(B), ["delivered"]);
    // The clipboard is not touched, and the next copy works as ever.
    assert_eq!(world.clipboard(A).as_deref(), Some("waiting"));
    world.copy(A, "next");
    world.advance(100);
    assert_eq!(world.history(B), ["next", "delivered"]);
    assert_eq!(world.history(A), ["next"]);
}

#[test]
fn an_unpaired_laptop_takes_its_clips_with_it() {
    let mut world = World::new(5);
    world.copy(A, "from a");
    world.advance(20);
    world.copy(B, "from b");
    world.advance(20);
    assert_eq!(world.history(A), ["from b", "from a"]);
    world.laptop(A).engine.remove_peer(B);
    assert_eq!(world.history(A), ["from a"]);
    // What is on the clipboard stays there.
    assert_eq!(world.clipboard(A).as_deref(), Some("from b"));
}

#[test]
fn text_over_the_limit_stays_here() {
    let mut engine = Engine::new(A, 1);
    engine.add_peer(B);
    engine.connected(B);
    let mut copy = |length| {
        let body = text(&"x".repeat(length));
        engine.local_change(at(0), LocalChange::Copied(body)).len()
    };
    assert_eq!(copy(MAX_TEXT_BYTES), 1);
    assert_eq!(copy(MAX_TEXT_BYTES + 1), 0);
}

#[test]
fn debug_output_never_contains_content() {
    let clip = Clip {
        id: ClipId {
            session: 1,
            number: 1,
        },
        origin: A,
        copied_at: at(0),
        order: 1,
        body: text("do not print me"),
    };
    assert!(!format!("{clip:?}").contains("print me"));
}

#[derive(Clone, Debug)]
enum Step {
    Copy(bool, u8),
    Wait(u64),
    Drop,
    Link,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        4 => (any::<bool>(), 0..5u8).prop_map(|(side, value)| Step::Copy(side, value)),
        4 => (150..1_500u64).prop_map(Step::Wait),
        1 => Just(Step::Drop),
        1 => Just(Step::Link),
    ]
}

proptest! {
    // Waits add up to less than two minutes, after which missed clips stay off the clipboard.
    /// Whatever people copy, and however often the connection drops, both clipboards end up
    /// the same once the laptops can talk.
    #[test]
    fn clipboards_always_agree_in_the_end(steps in prop::collection::vec(step(), 1..60)) {
        let mut world = World::new(30);
        for step in steps {
            match step {
                Step::Copy(side, value) => {
                    world.copy(if side { A } else { B }, &format!("value {value}"));
                    // Two copies on one laptop never share a moment.
                    world.advance(101);
                }
                Step::Wait(ms) => world.advance(ms),
                Step::Drop => world.unlink(),
                Step::Link => if !world.linked { world.link() },
            }
        }
        if !world.linked { world.link(); }
        world.advance(1_000);
        prop_assert_eq!(world.history(A), world.history(B));
        prop_assert_eq!(world.clipboard(A), world.clipboard(B));
    }

    /// The same with copies that come faster than any person makes them.
    #[test]
    fn rapid_copies_agree_too(gaps in prop::collection::vec((any::<bool>(), 0..150u64), 1..40)) {
        let mut world = World::new(30);
        for (number, (side, gap)) in gaps.into_iter().enumerate() {
            world.copy(if side { A } else { B }, &format!("value {number}"));
            world.advance(gap);
        }
        world.advance(1_000);
        prop_assert_eq!(world.clipboard(A), world.clipboard(B));
    }
}

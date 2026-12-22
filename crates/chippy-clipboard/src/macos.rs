//! macOS clipboard: there is no change event, so the change count is checked regularly.

use std::{
    io, mem,
    sync::mpsc::{Receiver, RecvTimeoutError},
    thread,
    time::Duration,
};

use chippy_core::{App, LocalChange, MAX_TEXT_BYTES, Rules};
use objc2::{
    available,
    rc::{Retained, autoreleasepool},
};
use objc2_app_kit::{
    NSApplicationActivationPolicy, NSPasteboard, NSPasteboardAccessBehavior,
    NSPasteboardContentsOptions, NSPasteboardTypeString, NSRunningApplication, NSWorkspace,
};
use objc2_foundation::{NSString, ns_string};

use crate::{Command, Error, Event, Sharing, chosen, copied};

const POLL: Duration = Duration::from_millis(250);

/// Markers from <http://nspasteboard.org> that password managers and other apps set.
const CONCEALED: &str = "org.nspasteboard.ConcealedType";
const TRANSIENT: &str = "org.nspasteboard.TransientType";
/// From the same place. Holds the bundle ID of the app that something came from.
const SOURCE: &str = "org.nspasteboard.source";

type OnEvent = Box<dyn FnMut(Event) + Send>;
/// Says which app is in front.
type Front = fn() -> Option<App>;

/// The command channel wakes the thread by itself. Closing it stops the thread.
pub struct Waker;

impl Waker {
    pub fn wake(&self) {}
    pub fn stop(&self) {}
}

/// The apps in the Dock, which leaves out helpers that have no window.
pub fn open_apps() -> Vec<App> {
    let running = NSWorkspace::sharedWorkspace().runningApplications();
    let own = NSRunningApplication::currentApplication().processIdentifier();
    running
        .iter()
        .filter(|app| {
            app.activationPolicy() == NSApplicationActivationPolicy::Regular
                && app.processIdentifier() != own
        })
        .filter_map(|app| {
            let id = app.bundleIdentifier()?.to_string();
            let name = app.localizedName().map(|name| name.to_string());
            Some(App::new(&id, name.as_deref().unwrap_or_default()))
        })
        .collect()
}

pub fn start(
    commands: Receiver<Command>,
    rules: Rules,
    mut on_event: OnEvent,
) -> Result<Waker, Error> {
    thread::Builder::new()
        .name("clipboard".into())
        .spawn(move || {
            let mut watcher = autoreleasepool(|_| {
                Watcher::new(NSPasteboard::generalPasteboard(), rules, app_in_front)
            });
            loop {
                match commands.recv_timeout(POLL) {
                    Ok(command) => {
                        autoreleasepool(|_| watcher.handle(command, &mut on_event));
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        autoreleasepool(|_| watcher.poll(&mut on_event));
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        })?;
    Ok(Waker)
}

struct Watcher {
    pasteboard: Retained<NSPasteboard>,
    rules: Rules,
    front: Front,
    /// The app that was in front at the last look.
    was_in_front: Option<App>,
    /// The change count already dealt with.
    handled: isize,
    /// How many changes have been reported.
    reported: u64,
    blocked: bool,
}

impl Watcher {
    fn new(pasteboard: Retained<NSPasteboard>, rules: Rules, front: Front) -> Self {
        Watcher {
            handled: pasteboard.changeCount(),
            pasteboard,
            rules,
            front,
            was_in_front: front(),
            reported: 0,
            blocked: false,
        }
    }

    fn poll(&mut self, on_event: &mut OnEvent) {
        let blocked = is_denied(&self.pasteboard);
        if blocked != self.blocked {
            self.blocked = blocked;
            on_event(Event::Blocked(blocked));
        }
        // macOS does not say who copied. The app in front now may have come there after the
        // copy, so the one before it counts too.
        let front = (self.front)();
        let before = mem::replace(&mut self.was_in_front, front.clone());
        let count = self.pasteboard.changeCount();
        if count == self.handled {
            return;
        }
        self.handled = count;
        let mut sources: Vec<App> = before.into_iter().chain(front).collect();
        let change = if blocked {
            LocalChange::Other
        } else {
            self.read_if_permitted(&mut sources)
        };
        self.reported += 1;
        on_event(Event::Changed {
            change,
            from: sources.into_iter().next(),
        });
    }

    /// Puts the app that the content names itself, if any, first in `sources`.
    fn read_if_permitted(&self, sources: &mut Vec<App>) -> LocalChange {
        // Reading may ask the user for permission, so look at what needs none first.
        if !self.rules.permit(&*sources) || has_type(&self.pasteboard, &[CONCEALED, TRANSIENT]) {
            return LocalChange::Other;
        }
        if has_type(&self.pasteboard, &[SOURCE])
            && let Some(id) = self
                .pasteboard
                .stringForType(&NSString::from_str(SOURCE))
                .map(|id| id.to_string())
                .filter(|id| !id.is_empty())
        {
            sources.insert(0, App::new(&id, ""));
            if !self.rules.permit(&*sources) {
                return LocalChange::Other;
            }
        }
        // SAFETY: a constant that AppKit defines on every supported version.
        let text = self
            .pasteboard
            .stringForType(unsafe { NSPasteboardTypeString });
        match text {
            None => LocalChange::Other,
            // Every unit of UTF-16 takes at least one byte in UTF-8.
            Some(text) if text.length() > MAX_TEXT_BYTES => LocalChange::TooLarge,
            Some(text) => copied(text.to_string()),
        }
    }

    fn handle(&mut self, command: Command, on_event: &mut OnEvent) {
        // The caller may have given up waiting, which is fine.
        match command {
            Command::Write {
                text,
                sharing,
                after,
                done,
            } => {
                let is_received = after.is_some();
                let result = if is_received && self.rules.paused {
                    Ok(false)
                } else {
                    self.write(&text, sharing, after)
                };
                if is_received && matches!(result, Ok(true)) {
                    on_event(Event::Received);
                }
                let _ = done.send(result);
            }
            Command::Choose { text, done } => {
                self.poll(on_event);
                let result = self.write(&text, Sharing::ThisLaptop, None).map(|_| {
                    self.reported += 1;
                    on_event(Event::Chosen(chosen(&self.rules, text)));
                });
                let _ = done.send(result);
            }
            Command::Read { done } => {
                let result = if is_denied(&self.pasteboard) {
                    Err(Error::Denied)
                } else {
                    // SAFETY: a constant that AppKit defines on every supported version.
                    let text = self
                        .pasteboard
                        .stringForType(unsafe { NSPasteboardTypeString })
                        .map(|text| text.to_string());
                    Ok(text.filter(|text| text.len() <= MAX_TEXT_BYTES))
                };
                let _ = done.send(result);
            }
            Command::SetRules { rules, done } => {
                self.poll(on_event);
                self.rules = rules;
                let _ = done.send(Ok(()));
            }
        }
    }

    fn write(&mut self, text: &str, sharing: Sharing, after: Option<u64>) -> Result<bool, Error> {
        let pasteboard = &self.pasteboard;
        let is_waiting = pasteboard.changeCount() != self.handled;
        if after.is_some_and(|after| after != self.reported || is_waiting) {
            return Ok(false);
        }
        // Keeps the text out of Universal Clipboard. Also clears what was there.
        let count = pasteboard
            .prepareForNewContentsWithOptions(NSPasteboardContentsOptions::CurrentHostOnly);
        // This change is ours, so the next poll leaves it alone.
        self.handled = count;
        if sharing == Sharing::Private {
            let marker = ns_string!("");
            pasteboard.setString_forType(marker, &NSString::from_str(CONCEALED));
            pasteboard.setString_forType(marker, &NSString::from_str(TRANSIENT));
        }
        // SAFETY: a constant that AppKit defines on every supported version.
        let string_type = unsafe { NSPasteboardTypeString };
        if pasteboard.setString_forType(&NSString::from_str(text), string_type) {
            Ok(true)
        } else {
            Err(io::Error::other("the pasteboard did not accept the text").into())
        }
    }
}

/// Since macOS 15.4 the user can refuse clipboard access for each app.
fn is_denied(pasteboard: &NSPasteboard) -> bool {
    available!(macos = 15.4)
        && pasteboard.accessBehavior() == NSPasteboardAccessBehavior::AlwaysDeny
}

fn app_in_front() -> Option<App> {
    let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    let id = app.bundleIdentifier()?.to_string();
    let name = app.localizedName().map(|name| name.to_string());
    Some(App::new(&id, name.as_deref().unwrap_or_default()))
}

/// Whether the content is there in any of these types. Asking needs no permission.
fn has_type(pasteboard: &NSPasteboard, wanted: &[&str]) -> bool {
    pasteboard.types().is_some_and(|types| {
        types
            .iter()
            .any(|name| wanted.contains(&name.to_string().as_str()))
    })
}

/// Each test has a pasteboard of its own, never the one of the person running it.
#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex, mpsc};

    use chippy_core::Body;

    use super::*;

    type Seen = Vec<(LocalChange, Option<App>)>;

    struct Test {
        watcher: Watcher,
        seen: Arc<Mutex<Seen>>,
        on_event: OnEvent,
    }

    fn notes() -> Option<App> {
        Some(App::new("com.example.notes", "Notes"))
    }

    fn vault() -> Option<App> {
        Some(App::new("org.keepassxc.keepassxc", "KeePassXC"))
    }

    impl Test {
        fn new(front: Front) -> Self {
            let pasteboard = NSPasteboard::pasteboardWithUniqueName();
            let seen = Arc::new(Mutex::new(Vec::new()));
            let sink = seen.clone();
            Test {
                watcher: Watcher::new(pasteboard, Rules::default(), front),
                seen,
                on_event: Box::new(move |event| match event {
                    Event::Changed { change, from } => {
                        sink.lock().unwrap().push((change, from));
                    }
                    Event::Chosen(change) => sink.lock().unwrap().push((change, None)),
                    Event::Received | Event::Blocked(_) => {}
                }),
            }
        }

        /// What another app does when someone copies in it.
        fn copy(&self, text: &str, markers: &[(&str, &str)]) {
            self.watcher.pasteboard.clearContents();
            for (kind, value) in markers {
                let (kind, value) = (NSString::from_str(kind), NSString::from_str(value));
                assert!(self.watcher.pasteboard.setString_forType(&value, &kind));
            }
            // SAFETY: a constant that AppKit defines on every supported version.
            let string_type = unsafe { NSPasteboardTypeString };
            let text = NSString::from_str(text);
            assert!(
                self.watcher
                    .pasteboard
                    .setString_forType(&text, string_type)
            );
        }

        fn poll(&mut self) -> Vec<LocalChange> {
            self.watcher.poll(&mut self.on_event);
            self.taken()
        }

        fn taken(&mut self) -> Vec<LocalChange> {
            let seen = std::mem::take(&mut *self.seen.lock().unwrap());
            seen.into_iter().map(|(change, _)| change).collect()
        }

        fn receive(&mut self, after: u64) -> bool {
            let (done, answer) = mpsc::channel();
            let write = Command::Write {
                text: "received".into(),
                sharing: Sharing::ThisLaptop,
                after: Some(after),
                done,
            };
            self.watcher.handle(write, &mut self.on_event);
            answer.recv().unwrap().unwrap()
        }

        fn set_rules(&mut self, rules: Rules) {
            let (done, answer) = mpsc::channel();
            self.watcher
                .handle(Command::SetRules { rules, done }, &mut self.on_event);
            answer.recv().unwrap().unwrap();
        }
    }

    impl Drop for Test {
        fn drop(&mut self) {
            self.watcher.pasteboard.clearContents();
        }
    }

    fn is_text(changes: &[LocalChange], expected: &str) -> bool {
        matches!(changes, [LocalChange::Copied(Body::Text(text))] if &**text == expected)
    }

    fn is_left_alone(changes: &[LocalChange]) -> bool {
        matches!(changes, [LocalChange::Other])
    }

    #[test]
    fn text_is_read_exactly_and_our_own_writes_are_not_reported() {
        let mut test = Test::new(notes);
        for text in ["plain", "  tabs\there\r\nends  \n", "नमस्ते বাংলা 👩‍👩‍👧 שלום"]
        {
            test.copy(text, &[]);
            assert!(is_text(&test.poll(), text));
            assert!(test.poll().is_empty());
        }
        for sharing in [Sharing::ThisLaptop, Sharing::Private] {
            assert!(test.watcher.write("ours", sharing, None).unwrap());
            assert!(test.poll().is_empty());
        }
    }

    #[test]
    fn private_content_is_left_alone() {
        let mut test = Test::new(notes);
        for marker in [CONCEALED, TRANSIENT] {
            test.copy("secret", &[(marker, "")]);
            assert!(is_left_alone(&test.poll()), "{marker}");
        }
    }

    #[test]
    fn ignored_apps_are_left_alone() {
        let mut test = Test::new(vault);
        test.copy("secret", &[]);
        assert!(is_left_alone(&test.poll()));
        // The window was closed right after copying, before Chippy looked.
        test.watcher.front = notes;
        test.copy("secret", &[]);
        assert!(is_left_alone(&test.poll()));
        test.copy("a note", &[]);
        assert!(is_text(&test.poll(), "a note"));
        // Something else is in front, but the content says where it came from.
        test.copy("secret", &[(SOURCE, "org.keepassxc.KeePassXC")]);
        assert!(is_left_alone(&test.poll()));
        test.copy("a note", &[(SOURCE, "com.example.other")]);
        test.watcher.poll(&mut test.on_event);
        let from = test.seen.lock().unwrap()[0].1.clone();
        assert_eq!(from.unwrap().id(), "com.example.other");
    }

    #[test]
    fn copies_count_under_the_rules_they_were_made_under() {
        let mut test = Test::new(notes);
        let mut paused = Rules::default();
        paused.paused = true;
        test.copy("before", &[]);
        test.set_rules(paused);
        assert!(is_text(&test.taken(), "before"));
        assert!(!test.receive(1), "nothing arrives while paused");
        test.copy("during", &[]);
        test.set_rules(Rules::default());
        assert!(is_left_alone(&test.taken()));
        test.copy("after", &[]);
        assert!(is_text(&test.poll(), "after"));
    }

    #[test]
    fn choosing_a_clip_counts_as_copying_it() {
        let mut test = Test::new(notes);
        let choose = |test: &mut Test, text: &str| {
            let (done, answer) = mpsc::channel();
            let text = text.into();
            test.watcher
                .handle(Command::Choose { text, done }, &mut test.on_event);
            answer.recv().unwrap().unwrap();
            test.taken()
        };
        test.copy("just before", &[]);
        let seen = choose(&mut test, "chosen");
        assert!(is_text(&seen[..1], "just before"), "a copy was skipped");
        assert!(is_text(&seen[1..], "chosen"));
        assert!(
            test.poll().is_empty(),
            "the choice was seen as another copy"
        );
        assert!(!test.receive(1), "the choice is newer than that");

        let mut paused = Rules::default();
        paused.paused = true;
        test.set_rules(paused);
        assert!(is_left_alone(&choose(&mut test, "while paused")));
    }

    #[test]
    fn text_over_the_limit_is_noticed_but_not_read() {
        let mut test = Test::new(notes);
        test.copy(&"x".repeat(MAX_TEXT_BYTES), &[]);
        assert!(is_text(&test.poll(), &"x".repeat(MAX_TEXT_BYTES)));
        for text in [
            "x".repeat(MAX_TEXT_BYTES + 1),
            "é".repeat(MAX_TEXT_BYTES / 2 + 1),
        ] {
            test.copy(&text, &[]);
            assert!(matches!(test.poll()[..], [LocalChange::TooLarge]));
        }
    }

    #[test]
    fn a_received_clip_never_replaces_a_newer_copy() {
        let mut test = Test::new(notes);
        test.copy("local", &[]);
        assert!(!test.receive(0), "not looked at yet");
        test.poll();
        assert!(!test.receive(0), "chosen before the copy");
        assert!(test.receive(1));
        assert!(test.receive(1), "our own write is not a copy");
    }
}

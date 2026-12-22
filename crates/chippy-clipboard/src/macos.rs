//! macOS clipboard: there is no change event, so the change count is checked regularly.

use std::{
    io,
    sync::mpsc::{Receiver, RecvTimeoutError},
    thread,
    time::Duration,
};

use chippy_core::{LocalChange, MAX_TEXT_BYTES};
use objc2::{available, rc::autoreleasepool};
use objc2_app_kit::{
    NSPasteboard, NSPasteboardAccessBehavior, NSPasteboardContentsOptions, NSPasteboardTypeString,
};
use objc2_foundation::{NSString, ns_string};

use crate::{Command, Error, Event, Sharing, copied};

const POLL: Duration = Duration::from_millis(250);

/// Markers from <http://nspasteboard.org> that password managers and other apps set.
const CONCEALED: &str = "org.nspasteboard.ConcealedType";
const TRANSIENT: &str = "org.nspasteboard.TransientType";

type OnEvent = Box<dyn FnMut(Event) + Send>;

/// The command channel wakes the thread by itself. Closing it stops the thread.
pub struct Waker;

impl Waker {
    pub fn wake(&self) {}
    pub fn stop(&self) {}
}

pub fn start(commands: Receiver<Command>, mut on_event: OnEvent) -> Result<Waker, Error> {
    thread::Builder::new()
        .name("clipboard".into())
        .spawn(move || {
            let mut watcher = autoreleasepool(|_| Watcher::new());
            loop {
                match commands.recv_timeout(POLL) {
                    Ok(command) => autoreleasepool(|_| watcher.handle(command)),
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
    /// The change count already dealt with.
    handled: isize,
    /// How many changes have been reported.
    reported: u64,
    blocked: bool,
}

impl Watcher {
    fn new() -> Self {
        Watcher {
            handled: NSPasteboard::generalPasteboard().changeCount(),
            reported: 0,
            blocked: false,
        }
    }

    fn poll(&mut self, on_event: &mut OnEvent) {
        let blocked = is_denied();
        if blocked != self.blocked {
            self.blocked = blocked;
            on_event(Event::Blocked(blocked));
        }
        let pasteboard = NSPasteboard::generalPasteboard();
        let count = pasteboard.changeCount();
        if count == self.handled {
            return;
        }
        self.handled = count;
        // Reading may ask the user for permission, so look at the types first.
        let change = if blocked || is_private(&pasteboard) {
            LocalChange::Other
        } else {
            read(&pasteboard).map_or(LocalChange::Other, copied)
        };
        self.reported += 1;
        on_event(Event::Changed(change));
    }

    fn handle(&mut self, command: Command) {
        // The caller may have given up waiting, which is fine.
        match command {
            Command::Write {
                text,
                sharing,
                after,
                done,
            } => {
                let _ = done.send(self.write(&text, sharing, after));
            }
            Command::Read { done } => {
                let result = if is_denied() {
                    Err(Error::Denied)
                } else {
                    let text = read(&NSPasteboard::generalPasteboard());
                    Ok(text.filter(|text| text.len() <= MAX_TEXT_BYTES))
                };
                let _ = done.send(result);
            }
        }
    }

    fn write(&mut self, text: &str, sharing: Sharing, after: Option<u64>) -> Result<bool, Error> {
        let pasteboard = NSPasteboard::generalPasteboard();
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
fn is_denied() -> bool {
    available!(macos = 15.4)
        && NSPasteboard::generalPasteboard().accessBehavior()
            == NSPasteboardAccessBehavior::AlwaysDeny
}

fn is_private(pasteboard: &NSPasteboard) -> bool {
    pasteboard.types().is_some_and(|types| {
        types.iter().any(|name| {
            let name = name.to_string();
            name == CONCEALED || name == TRANSIENT
        })
    })
}

fn read(pasteboard: &NSPasteboard) -> Option<String> {
    // SAFETY: a constant that AppKit defines on every supported version.
    let string_type = unsafe { NSPasteboardTypeString };
    pasteboard
        .stringForType(string_type)
        .map(|text| text.to_string())
}

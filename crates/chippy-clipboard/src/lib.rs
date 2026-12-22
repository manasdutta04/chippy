//! The system clipboard.
//!
//! One thread owns it. It reports what other apps copy and leaves out our own writes. Content
//! that is private, or that the user's [`Rules`] keep out, is not even read.

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
#[cfg(windows)]
#[path = "windows.rs"]
mod platform;
#[cfg(windows)]
mod windows_apps;

use std::sync::mpsc;

use chippy_core::{App, Body, LocalChange, MAX_TEXT_BYTES, Rules};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("another app kept the clipboard locked")]
    Busy,
    #[error("the system does not allow Chippy to read the clipboard")]
    Denied,
    #[error("the clipboard thread has stopped")]
    Stopped,
    #[error("the system refused a clipboard request: {0}")]
    System(#[from] std::io::Error),
}

/// Something the clipboard thread noticed.
#[derive(Clone, Debug)]
pub enum Event {
    Changed {
        change: LocalChange,
        /// The app it most likely came from, if that is known.
        from: Option<App>,
    },
    /// A received clip was put on the clipboard.
    Received,
    /// The system started or stopped refusing access.
    Blocked(bool),
}

/// Who else may see text that Chippy writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sharing {
    /// Ordinary text, kept out of the system's own cross-device clipboards.
    ThisLaptop,
    /// Also kept out of clipboard histories. Used for pairing tickets.
    Private,
}

enum Command {
    Write {
        text: String,
        sharing: Sharing,
        /// Write only if this many changes have been reported and none is waiting.
        after: Option<u64>,
        done: mpsc::Sender<Result<bool, Error>>,
    },
    Read {
        done: mpsc::Sender<Result<Option<String>, Error>>,
    },
    SetRules {
        rules: Rules,
        done: mpsc::Sender<Result<(), Error>>,
    },
}

/// Watches the clipboard until dropped.
pub struct Clipboard {
    commands: mpsc::Sender<Command>,
    waker: platform::Waker,
}

impl Clipboard {
    /// Starts watching. `on_event` runs on the clipboard thread and should return quickly.
    pub fn watch(
        rules: Rules,
        on_event: impl FnMut(Event) + Send + 'static,
    ) -> Result<Self, Error> {
        let (commands, inbox) = mpsc::channel();
        let waker = platform::start(inbox, rules, Box::new(on_event))?;
        Ok(Clipboard { commands, waker })
    }

    /// Replaces the clipboard with `text`, exactly as given.
    pub fn write(&self, text: String, sharing: Sharing) -> Result<(), Error> {
        self.ask(|done| Command::Write {
            text,
            sharing,
            after: None,
            done,
        })?;
        Ok(())
    }

    /// Writes a clip from another laptop, unless something was copied here first or sync is
    /// paused. `after` is how many [`Event::Changed`] had been reported when the clip was
    /// chosen. Returns whether the text was written.
    pub fn write_received(&self, text: String, after: u64) -> Result<bool, Error> {
        self.ask(|done| Command::Write {
            text,
            sharing: Sharing::ThisLaptop,
            after: Some(after),
            done,
        })
    }

    /// Reads the clipboard now, for something the user asked for.
    pub fn read(&self) -> Result<Option<String>, Error> {
        self.ask(|done| Command::Read { done })
    }

    /// Changes what is left alone. Anything copied before this call still falls under the old
    /// rules, even if Chippy had not looked at it yet.
    pub fn set_rules(&self, rules: Rules) -> Result<(), Error> {
        self.ask(|done| Command::SetRules { rules, done })
    }

    fn ask<T>(
        &self,
        command: impl FnOnce(mpsc::Sender<Result<T, Error>>) -> Command,
    ) -> Result<T, Error> {
        let (done, answer) = mpsc::channel();
        self.commands
            .send(command(done))
            .map_err(|_| Error::Stopped)?;
        self.waker.wake();
        answer.recv().map_err(|_| Error::Stopped)?
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        self.waker.stop();
    }
}

fn copied(text: String) -> LocalChange {
    if text.is_empty() {
        LocalChange::Other
    } else if text.len() > MAX_TEXT_BYTES {
        LocalChange::TooLarge
    } else {
        LocalChange::Copied(Body::Text(text.into()))
    }
}

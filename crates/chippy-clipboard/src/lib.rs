//! The system clipboard.
//!
//! One thread owns it. It reports what other apps copy, leaves out our own writes, and skips
//! anything an app has marked as private.

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
#[cfg(windows)]
#[path = "windows.rs"]
mod platform;

use std::sync::mpsc;

use chippy_core::{Body, LocalChange, MAX_TEXT_BYTES};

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
    Changed(LocalChange),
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
}

/// Watches the clipboard until dropped.
pub struct Clipboard {
    commands: mpsc::Sender<Command>,
    waker: platform::Waker,
}

impl Clipboard {
    /// Starts watching. `on_event` runs on the clipboard thread and should return quickly.
    pub fn watch(on_event: impl FnMut(Event) + Send + 'static) -> Result<Self, Error> {
        let (commands, inbox) = mpsc::channel();
        let waker = platform::start(inbox, Box::new(on_event))?;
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

    /// Writes a clip from another laptop, unless something was copied here first. `after` is
    /// how many [`Event::Changed`] had been reported when the clip was chosen. Returns whether
    /// the text was written.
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
    if text.is_empty() || text.len() > MAX_TEXT_BYTES {
        return LocalChange::Other;
    }
    LocalChange::Copied(Body::Text(text.into()))
}

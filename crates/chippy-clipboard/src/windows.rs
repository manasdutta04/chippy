//! Windows clipboard: change events through a message-only window.

use std::{
    io, ptr,
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

use chippy_core::{LocalChange, MAX_TEXT_BYTES, Rules};
use windows_sys::{
    Win32::{
        Foundation::{GlobalFree, HANDLE, HWND},
        System::{
            DataExchange::{
                AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
                GetClipboardOwner, IsClipboardFormatAvailable, OpenClipboard,
                RegisterClipboardFormatW, RemoveClipboardFormatListener, SetClipboardData,
            },
            LibraryLoader::GetModuleHandleW,
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
            Ole::CF_UNICODETEXT,
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetForegroundWindow,
            GetMessageW, HWND_MESSAGE, KillTimer, MSG, PEEK_MESSAGE_REMOVE_TYPE, PM_NOREMOVE,
            PM_REMOVE, PeekMessageW, PostMessageW, RegisterClassW, SetTimer, WM_APP,
            WM_CLIPBOARDUPDATE, WM_TIMER, WNDCLASSW,
        },
    },
    w,
};

use crate::{
    Command, Error, Event, Sharing, chosen, copied,
    windows_apps::{self, Names, Program},
};

const WM_COMMAND_WAITING: u32 = WM_APP;
const WM_STOP: u32 = WM_APP + 1;

/// How long a new copy is left alone, in milliseconds. Many programs, among them everything
/// written in .NET, copy in two steps: a promise to deliver the text, then the text. A reader
/// that comes in between waits for an answer that the program is too busy to give, and the
/// program finds the clipboard locked and tells its user that copying failed.
const SETTLE: u32 = 50;
/// A program that keeps changing the clipboard cannot put the look off for longer than this.
const LONGEST_SETTLE: Duration = Duration::from_millis(400);
const LOOK_TIMER: usize = 1;

/// Other apps hold the clipboard for a few milliseconds at a time.
const OPEN_ATTEMPTS: u32 = 25;
const OPEN_RETRY: Duration = Duration::from_millis(10);

type OnEvent = Box<dyn FnMut(Event) + Send>;

/// Reaches the clipboard thread through its window. A window handle may be used from any
/// thread for posting messages, so it is kept as a number.
pub struct Waker(isize);

impl Waker {
    pub fn wake(&self) {
        self.post(WM_COMMAND_WAITING);
    }

    pub fn stop(&self) {
        self.post(WM_STOP);
    }

    fn post(&self, message: u32) {
        // SAFETY: posting to a window that no longer exists fails without side effects.
        unsafe { PostMessageW(self.0 as HWND, message, 0, 0) };
    }
}

pub fn open_apps() -> Vec<chippy_core::App> {
    windows_apps::open()
}

pub fn start(commands: Receiver<Command>, rules: Rules, on_event: OnEvent) -> Result<Waker, Error> {
    let (ready, started) = mpsc::channel();
    thread::Builder::new()
        .name("clipboard".into())
        .spawn(move || match Watcher::new(rules) {
            Ok(watcher) => {
                if ready.send(Ok(Waker(watcher.window as isize))).is_ok() {
                    watcher.run(&commands, on_event);
                }
            }
            Err(error) => {
                let _ = ready.send(Err(error));
            }
        })?;
    started.recv().map_err(|_| Error::Stopped)?
}

struct Watcher {
    window: HWND,
    /// How many changes have been reported.
    reported: u64,
    /// When Windows announced the first change that has not been looked at yet.
    noticed: Option<Instant>,
    formats: PrivacyFormats,
    rules: Rules,
    names: Names,
}

/// Formats that say who may keep a copy.
/// <https://learn.microsoft.com/windows/win32/dataxchg/clipboard-formats#cloud-clipboard-and-clipboard-history-formats>
struct PrivacyFormats {
    exclude: u32,
    history: u32,
    cloud: u32,
}

impl Watcher {
    fn new(rules: Rules) -> Result<Self, Error> {
        // SAFETY: plain window and format registration with static, null-terminated names.
        // Registering a class that exists already fails, and creating the window still works.
        unsafe {
            let instance = GetModuleHandleW(ptr::null());
            let class = WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: instance,
                lpszClassName: w!("ChippyClipboard"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let window = CreateWindowExW(
                0,
                class.lpszClassName,
                ptr::null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                instance,
                ptr::null(),
            );
            if window.is_null() {
                return Err(io::Error::last_os_error().into());
            }
            // From here on, dropping the watcher cleans up the window.
            let watcher = Watcher {
                window,
                reported: 0,
                noticed: None,
                formats: PrivacyFormats {
                    exclude: RegisterClipboardFormatW(w!(
                        "ExcludeClipboardContentFromMonitorProcessing"
                    )),
                    history: RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory")),
                    cloud: RegisterClipboardFormatW(w!("CanUploadToCloudClipboard")),
                },
                rules,
                names: Names::default(),
            };
            if AddClipboardFormatListener(window) == 0 {
                return Err(io::Error::last_os_error().into());
            }
            Ok(watcher)
        }
    }

    fn run(mut self, commands: &Receiver<Command>, mut on_event: OnEvent) {
        let mut message = MSG::default();
        // SAFETY: `message` is valid for writes, and the window belongs to this thread.
        while unsafe { GetMessageW(&mut message, ptr::null_mut(), 0, 0) } > 0 {
            match message.message {
                WM_CLIPBOARDUPDATE => self.notice(&mut on_event),
                WM_TIMER if message.wParam == LOOK_TIMER => self.look_now(&mut on_event),
                WM_COMMAND_WAITING => {
                    while let Ok(command) = commands.try_recv() {
                        self.handle(command, &mut on_event);
                    }
                }
                WM_STOP => break,
                // SAFETY: `message` was filled in by GetMessageW.
                _ => unsafe {
                    DispatchMessageW(&message);
                },
            }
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
                self.catch_up(on_event);
                let result = self.write(&text, Sharing::ThisLaptop, None).map(|_| {
                    self.reported += 1;
                    on_event(Event::Chosen(chosen(&self.rules, text)));
                });
                let _ = done.send(result);
            }
            Command::Read { done } => {
                let text = self
                    .open()
                    .map(|open| open.text().filter(|text| text.len() <= MAX_TEXT_BYTES));
                let _ = done.send(text);
            }
            Command::SetRules { rules, done } => {
                self.catch_up(on_event);
                self.rules = rules;
                let _ = done.send(Ok(()));
            }
        }
    }

    /// Windows says the clipboard changed. The look follows once the copy has settled.
    fn notice(&mut self, on_event: &mut OnEvent) {
        // SAFETY: no preconditions.
        if unsafe { GetClipboardOwner() } == self.window {
            // Our own write. Nothing is waiting to be looked at because of it.
            return;
        }
        let first = *self.noticed.get_or_insert_with(Instant::now);
        if first.elapsed() >= LONGEST_SETTLE {
            self.look_now(on_event);
        } else {
            // Starts the timer again if it is already running.
            // SAFETY: the window belongs to this thread.
            unsafe { SetTimer(self.window, LOOK_TIMER, SETTLE, None) };
        }
    }

    fn look_now(&mut self, on_event: &mut OnEvent) {
        // SAFETY: the window belongs to this thread. Stopping a timer that is not running
        // fails without side effects.
        unsafe { KillTimer(self.window, LOOK_TIMER) };
        self.noticed = None;
        self.look(on_event);
    }

    /// Deals with every change that Windows has announced so far, without waiting for it to
    /// settle. What follows must know about it.
    fn catch_up(&mut self, on_event: &mut OnEvent) {
        let mut is_waiting = self.noticed.is_some();
        while self.update_is_waiting(PM_REMOVE) {
            is_waiting = true;
        }
        if is_waiting {
            self.look_now(on_event);
        }
    }

    /// Reports what another app just copied. Says nothing if the change was our own write.
    fn look(&mut self, on_event: &mut OnEvent) {
        // SAFETY: no preconditions.
        if unsafe { GetClipboardOwner() } == self.window {
            return;
        }
        let (change, from) = match self.open() {
            Ok(open) => {
                // The owner cannot change while the clipboard is open.
                // SAFETY: no preconditions.
                let (owner, front) = unsafe { (GetClipboardOwner(), GetForegroundWindow()) };
                let sources = windows_apps::sources(owner, front);
                let change = self.read_if_permitted(&open, &sources);
                drop(open);
                let from = sources.into_iter().next();
                (change, from.map(|program| self.names.named(program)))
            }
            Err(error) => {
                tracing::warn!(%error, "missed a clipboard change");
                (LocalChange::Other, None)
            }
        };
        self.reported += 1;
        on_event(Event::Changed { change, from });
    }

    fn read_if_permitted(&self, open: &OpenClipboardGuard, sources: &[Program]) -> LocalChange {
        let apps = sources.iter().map(|program| &program.app);
        if !self.rules.permit(apps) || self.is_private(open) {
            return LocalChange::Other;
        }
        open.text().map_or(LocalChange::Other, copied)
    }

    fn is_private(&self, open: &OpenClipboardGuard) -> bool {
        open.has(self.formats.exclude)
            || (open.has(self.formats.history)
                && open.data(self.formats.history, 4).is_none_or(|bytes| {
                    // Anything but a clear yes counts as no.
                    bytes.get(..4).is_none_or(|flag| flag == [0; 4])
                }))
    }

    fn write(&self, text: &str, sharing: Sharing, after: Option<u64>) -> Result<bool, Error> {
        let open = self.open()?;
        // Nobody else can change the clipboard from here on.
        if after.is_some_and(|after| after != self.reported || self.change_is_waiting()) {
            return Ok(false);
        }
        // SAFETY: this thread has the clipboard open.
        if unsafe { EmptyClipboard() } == 0 {
            return Err(io::Error::last_os_error().into());
        }
        let units: Vec<u8> = text
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        // The limits go first, so the text is never there without them.
        open.set(self.formats.cloud, &[0; 4])?;
        if sharing == Sharing::Private {
            open.set(self.formats.history, &[0; 4])?;
            open.set(self.formats.exclude, &[0; 4])?;
        }
        open.set(u32::from(CF_UNICODETEXT), &units)?;
        Ok(true)
    }

    /// Whether another app copied something that this thread has not looked at yet.
    fn change_is_waiting(&self) -> bool {
        // SAFETY: no preconditions.
        self.noticed.is_some()
            || unsafe { GetClipboardOwner() != self.window && self.update_is_waiting(PM_NOREMOVE) }
    }

    /// Whether Windows has announced a change that has not been dealt with, and with
    /// `PM_REMOVE` takes that announcement away.
    fn update_is_waiting(&self, remove: PEEK_MESSAGE_REMOVE_TYPE) -> bool {
        let mut message = MSG::default();
        // SAFETY: `message` is valid for writes, and the window belongs to this thread.
        unsafe {
            PeekMessageW(
                &mut message,
                self.window,
                WM_CLIPBOARDUPDATE,
                WM_CLIPBOARDUPDATE,
                remove,
            ) != 0
        }
    }

    fn open(&self) -> Result<OpenClipboardGuard, Error> {
        for attempt in 0..OPEN_ATTEMPTS {
            if attempt > 0 {
                thread::sleep(OPEN_RETRY);
            }
            // SAFETY: the window belongs to this thread. The guard closes the clipboard.
            if unsafe { OpenClipboard(self.window) } != 0 {
                return Ok(OpenClipboardGuard);
            }
        }
        Err(Error::Busy)
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        // SAFETY: the window belongs to this thread and is not used again.
        unsafe {
            RemoveClipboardFormatListener(self.window);
            DestroyWindow(self.window);
        }
    }
}

/// Proof that this thread has the clipboard open.
struct OpenClipboardGuard;

impl OpenClipboardGuard {
    fn has(&self, format: u32) -> bool {
        // SAFETY: no preconditions.
        unsafe { IsClipboardFormatAvailable(format) != 0 }
    }

    /// The first `limit` bytes of what is there in this format.
    fn data(&self, format: u32, limit: usize) -> Option<Vec<u8>> {
        // SAFETY: the clipboard is open, so the handle stays valid while it is locked here. The
        // copy is no longer than the size the system reports for the same block.
        unsafe {
            let handle = GetClipboardData(format);
            if handle.is_null() {
                return None;
            }
            let start = GlobalLock(handle).cast::<u8>();
            if start.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(start, GlobalSize(handle).min(limit)).to_vec();
            GlobalUnlock(handle);
            Some(bytes)
        }
    }

    /// Cut off just past the limit if it is longer. That is enough to see that it is too
    /// large, without copying all of something huge.
    fn text(&self) -> Option<String> {
        let format = u32::from(CF_UNICODETEXT);
        if !self.has(format) {
            return None;
        }
        let units: Vec<u16> = self
            // Every unit of UTF-16 takes at least one byte in UTF-8.
            .data(format, (MAX_TEXT_BYTES + 1) * 2)?
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .take_while(|&unit| unit != 0)
            .collect();
        Some(String::from_utf16_lossy(&units))
    }

    fn set(&self, format: u32, bytes: &[u8]) -> Result<(), Error> {
        // SAFETY: the block is exactly `bytes.len()` long and unlocked before it is handed
        // over. The system owns it after SetClipboardData succeeds, and only then.
        unsafe {
            let block = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
            if block.is_null() {
                return Err(io::Error::last_os_error().into());
            }
            let start = GlobalLock(block).cast::<u8>();
            if start.is_null() {
                let error = io::Error::last_os_error();
                GlobalFree(block);
                return Err(error.into());
            }
            ptr::copy_nonoverlapping(bytes.as_ptr(), start, bytes.len());
            GlobalUnlock(block);
            if SetClipboardData(format, block as HANDLE).is_null() {
                let error = io::Error::last_os_error();
                GlobalFree(block);
                return Err(error.into());
            }
        }
        Ok(())
    }
}

impl Drop for OpenClipboardGuard {
    fn drop(&mut self) {
        // SAFETY: this guard only exists while this thread has the clipboard open.
        unsafe { CloseClipboard() };
    }
}

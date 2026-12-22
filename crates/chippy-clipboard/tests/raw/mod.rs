//! Copies and pastes the way other apps do, without Chippy's own code.

use std::{ptr, thread, time::Duration};

use windows_sys::{
    Win32::{
        System::{
            DataExchange::{
                CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard,
                RegisterClipboardFormatW, SetClipboardData,
            },
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
            Ole::CF_UNICODETEXT,
        },
        UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE},
    },
    w,
};

/// Copies `text` together with other formats.
pub fn copy(text: &str, others: &[(&str, &[u8])]) {
    open();
    fill(text, others);
    close();
}

/// Copies `text` and at once locks the clipboard again.
pub fn copy_and_hold(text: &str, time: Duration) {
    open();
    fill(text, &[]);
    close();
    open();
    thread::sleep(time);
    close();
}

/// Copies `text` the way programs built on OLE do, which includes everything written in .NET:
/// first a promise to deliver the text, and a moment later the text itself, without answering
/// anyone in between. Returns whether the second step got hold of the clipboard.
pub fn copy_in_two_steps(text: &str) -> bool {
    // A promise needs a window that can be asked to keep it.
    // SAFETY: plain window creation with static, null-terminated names. `STATIC` is a class
    // that every Windows has.
    let window = unsafe {
        CreateWindowExW(
            0,
            w!("STATIC"),
            ptr::null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null(),
        )
    };
    assert!(!window.is_null());
    let try_open = || {
        // SAFETY: the window belongs to this thread.
        (0..30).any(|attempt| {
            thread::sleep(Duration::from_millis(if attempt == 0 { 0 } else { 10 }));
            unsafe { OpenClipboard(window) != 0 }
        })
    };
    assert!(try_open(), "the clipboard stayed locked");
    // SAFETY: the clipboard is open. No data means "ask me when someone wants it".
    unsafe {
        assert_ne!(EmptyClipboard(), 0);
        SetClipboardData(u32::from(CF_UNICODETEXT), ptr::null_mut());
    }
    close();
    thread::sleep(Duration::from_millis(2));
    let is_mine = try_open();
    if is_mine {
        let units = text.encode_utf16().chain([0]);
        let bytes: Vec<u8> = units.flat_map(u16::to_le_bytes).collect();
        set(u32::from(CF_UNICODETEXT), &bytes);
        close();
    }
    // Whoever was waiting for the promise gets its answer now: there is nobody to ask.
    // SAFETY: the window belongs to this thread and is not used again.
    unsafe { DestroyWindow(window) };
    is_mine
}

/// What is there in one format.
pub fn read(format: &str) -> Option<Vec<u8>> {
    let format = register(format);
    open();
    // SAFETY: the clipboard is open, and the block is as long as the system says.
    let bytes = unsafe {
        let block = GetClipboardData(format);
        (!block.is_null()).then(|| {
            let start = GlobalLock(block).cast::<u8>();
            let bytes = std::slice::from_raw_parts(start, GlobalSize(block)).to_vec();
            GlobalUnlock(block);
            bytes
        })
    };
    close();
    bytes
}

fn open() {
    for _ in 0..500 {
        // SAFETY: no window is needed to open the clipboard.
        if unsafe { OpenClipboard(ptr::null_mut()) } != 0 {
            return;
        }
        thread::sleep(Duration::from_millis(1));
    }
    panic!("the clipboard stayed locked");
}

fn close() {
    // SAFETY: only called after `open`.
    unsafe { CloseClipboard() };
}

fn fill(text: &str, others: &[(&str, &[u8])]) {
    // SAFETY: the clipboard is open.
    assert_ne!(unsafe { EmptyClipboard() }, 0);
    for (format, bytes) in others {
        set(register(format), bytes);
    }
    let units = text.encode_utf16().chain([0]);
    let bytes: Vec<u8> = units.flat_map(u16::to_le_bytes).collect();
    set(u32::from(CF_UNICODETEXT), &bytes);
}

fn register(format: &str) -> u32 {
    let name: Vec<u16> = format.encode_utf16().chain([0]).collect();
    // SAFETY: the name is null-terminated.
    unsafe { RegisterClipboardFormatW(name.as_ptr()) }
}

fn set(format: u32, bytes: &[u8]) {
    // SAFETY: the block is as long as `bytes`, and belongs to the system afterwards.
    unsafe {
        let block = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        assert!(!block.is_null());
        ptr::copy_nonoverlapping(bytes.as_ptr(), GlobalLock(block).cast(), bytes.len());
        GlobalUnlock(block);
        assert!(!SetClipboardData(format, block).is_null());
    }
}

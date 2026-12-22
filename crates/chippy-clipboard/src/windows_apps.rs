//! Which app a window belongs to.

use std::{collections::HashMap, path::Path, ptr};

use chippy_core::App;
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM},
        Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongW, GetWindowTextLengthW,
            GetWindowThreadProcessId, IsWindowVisible, WS_EX_TOOLWINDOW,
        },
    },
    core::PCWSTR,
};

/// Draws the frame of Store apps, so it says nothing about which one is in front.
const FRAME_HOST: &str = "applicationframehost.exe";
/// Copies on behalf of any app that shows web content.
const WEB_VIEW: &str = "msedgewebview2.exe";

pub struct Program {
    path: String,
    /// Named after its file, which is all that the rules need.
    pub app: App,
}

/// The programs something may have been copied from, the most likely one first. `owner` is the
/// window that filled the clipboard, if it still exists, and `front` the one in use.
pub fn sources(owner: HWND, front: HWND) -> Vec<Program> {
    let front = program(front).filter(|front| front.app.id() != FRAME_HOST);
    let mut sources: Vec<Program> = program(owner).into_iter().chain(front).collect();
    if sources.len() == 2 && sources[0].app.id() == WEB_VIEW {
        sources.swap(0, 1);
    }
    sources
}

/// The programs that have a window of their own on screen. Store apps are missing, because
/// their windows all belong to one program that draws the frame.
pub fn open() -> Vec<App> {
    unsafe extern "system" fn collect(window: HWND, windows: LPARAM) -> i32 {
        // SAFETY: `windows` is the list that `open` passed in, which outlives the call. The
        // other calls only ask about a window.
        unsafe {
            let is_an_app = IsWindowVisible(window) != 0
                && GetWindow(window, GW_OWNER).is_null()
                && GetWindowTextLengthW(window) > 0
                && GetWindowLongW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0;
            if is_an_app {
                (*(windows as *mut Vec<isize>)).push(window as isize);
            }
        }
        1
    }
    let mut windows: Vec<isize> = Vec::new();
    // SAFETY: the callback gets a pointer to `windows`, which lives until this returns.
    unsafe { EnumWindows(Some(collect), (&raw mut windows) as LPARAM) };
    let mut names = Names::default();
    // SAFETY: no preconditions.
    let own = unsafe { windows_sys::Win32::System::Threading::GetCurrentProcessId() };
    windows
        .into_iter()
        .filter(|window| {
            let mut process = 0;
            // SAFETY: `process` is valid for writes.
            unsafe { GetWindowThreadProcessId(*window as HWND, &mut process) };
            process != own
        })
        .filter_map(|window| program(window as HWND))
        .filter(|program| ![FRAME_HOST, WEB_VIEW].contains(&program.app.id()))
        .map(|program| names.named(program))
        .collect()
}

fn program(window: HWND) -> Option<Program> {
    let path = path_of(window)?;
    let file = Path::new(&path);
    let app = App::new(
        &file.file_name()?.to_string_lossy(),
        &file.file_stem()?.to_string_lossy(),
    );
    Some(Program { path, app })
}

/// What programs call themselves. Read from the program file once and then kept.
#[derive(Default)]
pub struct Names(HashMap<String, App>);

impl Names {
    /// Reads from disk, so not for while the clipboard is open.
    pub fn named(&mut self, program: Program) -> App {
        let Program { path, app } = program;
        if let Some(app) = self.0.get(&path) {
            return app.clone();
        }
        let app = description(&path).map_or(app.clone(), |name| App::new(app.id(), &name));
        self.0.insert(path, app.clone());
        app
    }
}

fn path_of(window: HWND) -> Option<String> {
    if window.is_null() {
        return None;
    }
    let mut path = [0u16; 1024];
    let mut length = u32::try_from(path.len()).ok()?;
    // SAFETY: `length` is the size of `path`, and the process handle is closed again. A window
    // that has just closed makes the first call fail.
    let known = unsafe {
        let mut process = 0;
        if GetWindowThreadProcessId(window, &mut process) == 0 {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if process.is_null() {
            return None;
        }
        let known =
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, path.as_mut_ptr(), &mut length);
        CloseHandle(process);
        known
    };
    let path = path.get(..usize::try_from(length).ok()?)?;
    (known != 0).then(|| String::from_utf16_lossy(path))
}

/// What a program calls itself, such as "Google Chrome" for `chrome.exe`.
fn description(path: &str) -> Option<String> {
    let path = wide(path);
    // SAFETY: the path is null-terminated and the buffer has the size that Windows asked for.
    let info = unsafe {
        let size = GetFileVersionInfoSizeW(path.as_ptr(), ptr::null_mut());
        let mut info = vec![0u8; usize::try_from(size).ok()?];
        if size == 0 || GetFileVersionInfoW(path.as_ptr(), 0, size, info.as_mut_ptr().cast()) == 0 {
            return None;
        }
        info
    };
    // The language and code page that the texts are filed under.
    let &[a, b, c, d, ..] = value(&info, "\\VarFileInfo\\Translation", 1)? else {
        return None;
    };
    let (language, page) = (u16::from_le_bytes([a, b]), u16::from_le_bytes([c, d]));
    let key = format!("\\StringFileInfo\\{language:04x}{page:04x}\\FileDescription");
    let units: Vec<u16> = value(&info, &key, 2)?
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|&unit| unit != 0)
        .collect();
    let text = String::from_utf16_lossy(&units);
    (!text.trim().is_empty()).then_some(text)
}

/// Looks up one value. Windows counts texts in units of two bytes and other values in bytes.
fn value<'a>(info: &'a [u8], key: &str, unit: usize) -> Option<&'a [u8]> {
    let key = wide(key);
    let mut start = ptr::null_mut();
    let mut length = 0;
    // SAFETY: `info` came from GetFileVersionInfoW and the key is null-terminated.
    let found = unsafe {
        VerQueryValueW(
            info.as_ptr().cast(),
            key.as_ptr() as PCWSTR,
            &mut start,
            &mut length,
        )
    };
    if found == 0 || start.is_null() {
        return None;
    }
    // The result points into `info`. Taking it as a range of that keeps a wrong length harmless.
    let from = (start as usize).checked_sub(info.as_ptr() as usize)?;
    let size = usize::try_from(length).ok()?.checked_mul(unit)?;
    info.get(from..from.checked_add(size)?)
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_known_by_the_name_they_give_themselves() {
        let folder = std::env::var("SystemRoot").unwrap();
        // The text depends on the language of Windows.
        let name = description(&format!("{folder}\\explorer.exe")).unwrap();
        assert!(name.len() > "explorer".len());
        assert_eq!(description(&format!("{folder}\\win.ini")), None);
        assert_eq!(description("no such file"), None);
        assert!(sources(ptr::null_mut(), ptr::null_mut()).is_empty());
        // Whatever is open on this computer. Each entry is a program file with a name.
        for app in open() {
            assert!(app.id().ends_with(".exe") && !app.name().is_empty());
            assert!(![FRAME_HOST, WEB_VIEW].contains(&app.id()));
        }
    }
}

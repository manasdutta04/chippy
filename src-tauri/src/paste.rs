//! Pasting into the app that was in use before the panel opened.
//!
//! Only Windows so far. On macOS nothing is ever found to paste into, so the panel copies and
//! says which keys to press.

#[cfg(windows)]
pub use windows::*;

#[cfg(not(windows))]
pub use elsewhere::*;

#[cfg(not(windows))]
mod elsewhere {
    /// A window of another app. There is none yet on this system.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum Target {}

    impl Target {
        pub fn centre(self) -> Option<(f64, f64)> {
            match self {}
        }

        pub fn activate(self) {
            match self {}
        }

        pub fn paste(self) -> bool {
            match self {}
        }
    }

    pub fn watch() {}

    pub fn target() -> Option<Target> {
        None
    }

    pub fn types_a_character(_key: u16, _with_shift: bool) -> bool {
        false
    }
}

#[cfg(windows)]
mod windows {
    use std::{
        ffi::c_void,
        mem::size_of,
        ptr,
        sync::atomic::{AtomicIsize, Ordering},
        thread::sleep,
        time::{Duration, Instant},
    };

    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, RECT},
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
        System::Threading::{
            GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken,
            PROCESS_QUERY_LIMITED_INFORMATION,
        },
        UI::{
            Accessibility::{HWINEVENTHOOK, SetWinEventHook},
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, GetKeyboardLayoutList, HKL, INPUT, INPUT_0, INPUT_KEYBOARD,
                KEYBDINPUT, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MapVirtualKeyExW, MapVirtualKeyW,
                SendInput, ToUnicodeEx, VK_CONTROL, VK_LCONTROL, VK_LWIN, VK_MENU, VK_RMENU,
                VK_RWIN, VK_SHIFT, VK_V,
            },
            WindowsAndMessaging::{
                EVENT_SYSTEM_FOREGROUND, GetClassNameW, GetForegroundWindow, GetWindowRect,
                GetWindowThreadProcessId, IsWindow, SetForegroundWindow, WINEVENT_OUTOFCONTEXT,
                WINEVENT_SKIPOWNPROCESS,
            },
        },
    };

    /// How long to wait for the other app to come to the front.
    const FOCUS: Duration = Duration::from_millis(300);
    /// How long to wait for Ctrl, Alt, Shift and the Windows key to be let go.
    const RELEASE: Duration = Duration::from_millis(1500);
    const STEP: Duration = Duration::from_millis(5);

    /// The taskbar and what opens from it. Going through these on the way to Chippy's icon
    /// does not change which app the user was in.
    const ON_THE_WAY: &[&str] = &[
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "NotifyIconOverflowWindow",
        "TopLevelWindowForOverflowXamlIsland",
        "Windows.UI.Core.CoreWindow",
        "XamlExplorerHostIslandWindow",
        "MultitaskingViewFrame",
        "ForegroundStaging",
        "TaskListThumbnailWnd",
    ];
    /// The desktop. From there, there is no app to paste into.
    const DESKTOP: &[&str] = &["Progman", "WorkerW"];

    /// The window of another app that was last in front, or 0.
    static LAST_APP: AtomicIsize = AtomicIsize::new(0);

    /// A window of another app.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Target(isize);

    enum Kind {
        App,
        OnTheWay,
        Nothing,
    }

    fn kind(window: HWND) -> Kind {
        let mut process = 0;
        let mut name = [0u16; 64];
        // SAFETY: both buffers are valid for writes of the sizes given. A window that has
        // gone leaves them empty.
        let length = unsafe {
            GetWindowThreadProcessId(window, &mut process);
            GetClassNameW(window, name.as_mut_ptr(), 64)
        };
        let name = String::from_utf16_lossy(&name[..usize::try_from(length).unwrap_or(0)]);
        // SAFETY: no preconditions.
        if window.is_null() || process == 0 || DESKTOP.contains(&&*name) {
            Kind::Nothing
        } else if process == unsafe { GetCurrentProcessId() } || ON_THE_WAY.contains(&&*name) {
            Kind::OnTheWay
        } else {
            Kind::App
        }
    }

    unsafe extern "system" fn in_front(
        _: HWINEVENTHOOK,
        _: u32,
        window: HWND,
        _: i32,
        _: i32,
        _: u32,
        _: u32,
    ) {
        match kind(window) {
            Kind::App => LAST_APP.store(window as isize, Ordering::Relaxed),
            Kind::Nothing => LAST_APP.store(0, Ordering::Relaxed),
            Kind::OnTheWay => {}
        }
    }

    /// Starts noting which app is in front. Only a window handle is kept, in memory. Call on
    /// the main thread, which is where Windows then reports changes.
    pub fn watch() {
        // SAFETY: the callback is a plain function that lives as long as the program, and no
        // module handle is needed for a hook that runs in this process.
        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                ptr::null_mut(),
                Some(in_front),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        if hook.is_null() {
            tracing::warn!("cannot tell which app is in front");
        }
        // Whatever is in front as Chippy starts.
        // SAFETY: no preconditions.
        let window = unsafe { GetForegroundWindow() };
        if matches!(kind(window), Kind::App) {
            LAST_APP.store(window as isize, Ordering::Relaxed);
        }
    }

    /// The app to paste into: the one in front, or the one that was before the taskbar or
    /// Chippy itself.
    pub fn target() -> Option<Target> {
        // SAFETY: no preconditions.
        let front = unsafe { GetForegroundWindow() };
        let window = match kind(front) {
            Kind::App => front as isize,
            Kind::OnTheWay => LAST_APP.load(Ordering::Relaxed),
            Kind::Nothing => 0,
        };
        // SAFETY: asking about a handle that is no longer a window is allowed.
        (window != 0 && unsafe { IsWindow(window as HWND) } != 0).then_some(Target(window))
    }

    impl Target {
        fn window(self) -> HWND {
            self.0 as HWND
        }

        /// The middle of the window, in screen pixels.
        pub fn centre(self) -> Option<(f64, f64)> {
            let mut rect = RECT::default();
            // SAFETY: `rect` is valid for writes.
            if unsafe { GetWindowRect(self.window(), &mut rect) } == 0 {
                return None;
            }
            let middle = |a: i32, b: i32| (f64::from(a) + f64::from(b)) / 2.0;
            Some((middle(rect.left, rect.right), middle(rect.top, rect.bottom)))
        }

        /// Asks Windows to bring the app to the front. It does if Chippy is in front now.
        pub fn activate(self) {
            // SAFETY: a handle that is no longer a window is refused.
            unsafe { SetForegroundWindow(self.window()) };
        }

        fn is_in_front(self) -> bool {
            // SAFETY: no preconditions.
            unsafe { GetForegroundWindow() == self.window() }
        }

        /// Windows drops keys sent to an app that runs as administrator when Chippy does not.
        fn takes_keys(self) -> bool {
            let mut process = 0;
            // SAFETY: `process` is valid for writes, and the handle is closed again.
            unsafe {
                GetWindowThreadProcessId(self.window(), &mut process);
                let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
                if handle.is_null() {
                    return false;
                }
                let theirs = is_elevated(handle);
                CloseHandle(handle);
                let ours = is_elevated(GetCurrentProcess());
                matches!((theirs, ours), (Some(false), _) | (Some(true), Some(true)))
            }
        }

        /// Brings the app to the front and presses Ctrl+V in it. Returns false if that could
        /// not be done. Then nothing was pressed, and Chippy may still be in front.
        pub fn paste(self) -> bool {
            if !self.takes_keys() {
                tracing::info!("not pasting: the app does not take keys from Chippy");
                return false;
            }
            self.activate();
            if !wait(FOCUS, || self.is_in_front()) {
                tracing::info!("not pasting: the app did not come to the front");
                return false;
            }
            // Keys that are still down from the shortcut would turn Ctrl+V into something
            // else.
            if !wait(RELEASE, || !a_modifier_is_down()) || !self.is_in_front() {
                tracing::info!("not pasting: keys were held down, or the app went away");
                return false;
            }
            press_ctrl_v()
        }
    }

    fn wait(limit: Duration, mut is_done: impl FnMut() -> bool) -> bool {
        let end = Instant::now() + limit;
        loop {
            if is_done() {
                return true;
            }
            if Instant::now() >= end {
                return false;
            }
            sleep(STEP);
        }
    }

    /// # Safety
    /// `process` must be a process handle that allows asking for its token.
    unsafe fn is_elevated(process: HANDLE) -> Option<bool> {
        let mut token: HANDLE = ptr::null_mut();
        let mut elevation = TOKEN_ELEVATION::default();
        let mut length = 0;
        // SAFETY: the buffers are valid for writes of the sizes given, and the token is
        // closed again.
        unsafe {
            if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
                return None;
            }
            let is_known = GetTokenInformation(
                token,
                TokenElevation,
                (&raw mut elevation).cast::<c_void>(),
                u32::try_from(size_of::<TOKEN_ELEVATION>()).unwrap_or_default(),
                &mut length,
            ) != 0;
            CloseHandle(token);
            is_known.then_some(elevation.TokenIsElevated != 0)
        }
    }

    fn a_modifier_is_down() -> bool {
        [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN]
            .into_iter()
            // SAFETY: no preconditions. The top bit says that the key is down now.
            .any(|key| unsafe { GetAsyncKeyState(i32::from(key)) } < 0)
    }

    fn press_ctrl_v() -> bool {
        let key = |key: u16, is_up: bool| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key,
                    // Some apps read this number instead. It fits in 16 bits.
                    // SAFETY: no preconditions.
                    wScan: unsafe { MapVirtualKeyW(u32::from(key), MAPVK_VK_TO_VSC) } as u16,
                    dwFlags: if is_up { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let keys = [
            key(VK_CONTROL, false),
            key(VK_V, false),
            key(VK_V, true),
            key(VK_CONTROL, true),
        ];
        let size = i32::try_from(size_of::<INPUT>()).unwrap_or_default();
        // SAFETY: `keys` holds four inputs of the size given.
        unsafe { SendInput(4, keys.as_ptr(), size) == 4 }
    }

    /// Whether Ctrl+Alt with this key types something on one of the user's keyboard
    /// layouts. On many layouts the right Alt key counts as Ctrl+Alt and reaches a third
    /// character on each key. A shortcut on such a key would make that character impossible
    /// to type. `key` is the number Windows gives the key.
    pub fn types_a_character(key: u16, with_shift: bool) -> bool {
        let mut layouts: [HKL; 32] = [ptr::null_mut(); 32];
        // SAFETY: the buffer holds as many layouts as it is said to.
        let count = unsafe { GetKeyboardLayoutList(32, layouts.as_mut_ptr()) };
        let count = usize::try_from(count).unwrap_or(0).min(layouts.len());
        let mut held = vec![VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU];
        if with_shift {
            held.push(VK_SHIFT);
        }
        layouts[..count]
            .iter()
            .any(|layout| types(*layout, key, &held))
    }

    /// Whether the key gives a character, or starts an accent, with these keys held down.
    fn types(layout: HKL, key: u16, held: &[u16]) -> bool {
        let mut keyboard = [0u8; 256];
        for key in held {
            keyboard[usize::from(*key)] = 0x80;
        }
        let mut typed = [0u16; 8];
        // SAFETY: the buffers have the sizes given. Flag 4 leaves the keyboard's own state,
        // such as an accent that is waiting for its letter, as it is.
        let count = unsafe {
            let scan = MapVirtualKeyExW(u32::from(key), MAPVK_VK_TO_VSC, layout);
            ToUnicodeEx(
                u32::from(key),
                scan,
                keyboard.as_ptr(),
                typed.as_mut_ptr(),
                8,
                4,
                layout,
            )
        };
        // Below zero is an accent. Ctrl with a letter gives a control code, which is not
        // something anyone types.
        count < 0 || (count > 0 && typed[0] >= 0x20)
    }

    #[cfg(test)]
    mod tests {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;

        use super::*;

        #[test]
        fn a_layout_says_what_a_key_types() {
            // SAFETY: no preconditions. Zero means this thread.
            let layout = unsafe { GetKeyboardLayout(0) };
            assert!(types(layout, VK_V, &[]), "V types a letter");
            assert!(
                !types(layout, VK_V, &[VK_CONTROL, VK_LCONTROL]),
                "Ctrl+V does not"
            );
            assert!(!types(layout, VK_SHIFT, &[]));
            // Runs over whatever layouts this computer has. The answer depends on them.
            let _ = types_a_character(VK_V, false);
            let _ = types_a_character(VK_V, true);
        }

        #[test]
        fn the_shell_and_chippy_are_not_apps_to_paste_into() {
            assert!(matches!(kind(ptr::null_mut()), Kind::Nothing));
            // A handle that was never a window.
            assert!(matches!(kind(usize::MAX as HWND), Kind::Nothing));
            assert!(Target(usize::MAX as isize).centre().is_none());
            assert!(!Target(usize::MAX as isize).takes_keys());
            // SAFETY: the current process always allows this.
            assert!(unsafe { is_elevated(GetCurrentProcess()) }.is_some());
        }
    }
}

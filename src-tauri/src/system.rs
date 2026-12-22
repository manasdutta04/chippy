//! Small things each system does its own way.

/// What people call this laptop.
// NSHost is deprecated for looking up other computers. For the name this Mac was given in
// System Settings it is still the simplest source.
#[cfg_attr(target_os = "macos", allow(deprecated))]
pub fn laptop_name() -> String {
    #[cfg(target_os = "macos")]
    let name = objc2_foundation::NSHost::currentHost()
        .localizedName()
        .map(|name| name.to_string());
    #[cfg(not(target_os = "macos"))]
    let name = std::env::var("COMPUTERNAME").ok();
    name.unwrap_or_default()
}

/// Stops macOS from slowing Chippy down because it has no window. The Mac can still sleep.
pub fn stay_awake() {
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{NSActivityOptions, NSProcessInfo, ns_string};
        let activity = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
            NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
            ns_string!("Keeping the clipboard in sync"),
        );
        // Ends with the app.
        std::mem::forget(activity);
    }
}

/// Whether the tray menu is open, or something in it was chosen a moment ago. Replacing the
/// menu then would lose the click. Only for the main thread.
#[cfg(windows)]
pub fn is_menu_in_use() -> bool {
    use std::ptr;
    use windows_sys::Win32::{
        System::Threading::GetCurrentThreadId,
        UI::WindowsAndMessaging::{
            GUI_INMENUMODE, GUI_POPUPMENUMODE, GUITHREADINFO, GetGUIThreadInfo, MSG, PM_NOREMOVE,
            PeekMessageW, WM_COMMAND,
        },
    };
    let mut info = GUITHREADINFO {
        cbSize: u32::try_from(size_of::<GUITHREADINFO>()).unwrap_or_default(),
        ..Default::default()
    };
    let mut message = MSG::default();
    // SAFETY: both structs are valid for writes, and `cbSize` is set.
    unsafe {
        let known = GetGUIThreadInfo(GetCurrentThreadId(), &mut info) != 0;
        let is_open = known && info.flags & (GUI_INMENUMODE | GUI_POPUPMENUMODE) != 0;
        is_open
            || PeekMessageW(
                &mut message,
                ptr::null_mut(),
                WM_COMMAND,
                WM_COMMAND,
                PM_NOREMOVE,
            ) != 0
    }
}

/// Nobody has looked yet at what replacing an open menu does on macOS.
#[cfg(not(windows))]
pub fn is_menu_in_use() -> bool {
    false
}

#[cfg(all(test, windows))]
mod tests {
    use std::{
        ptr,
        sync::atomic::{AtomicBool, Ordering},
        thread,
    };

    use windows_sys::{
        Win32::{
            Foundation::{GENERIC_ALL, HWND},
            System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop},
            UI::WindowsAndMessaging::{
                AppendMenuW, CreatePopupMenu, CreateWindowExW, DestroyMenu, DestroyWindow, EndMenu,
                KillTimer, MF_STRING, PostMessageW, SetTimer, TrackPopupMenu, WM_COMMAND, WS_POPUP,
            },
        },
        w,
    };

    use super::is_menu_in_use;

    static WAS_NOTICED: AtomicBool = AtomicBool::new(false);

    unsafe extern "system" fn look_and_close(_: HWND, _: u32, _: usize, _: u32) {
        WAS_NOTICED.store(is_menu_in_use(), Ordering::Relaxed);
        // SAFETY: called on the thread that shows the menu.
        unsafe { EndMenu() };
    }

    #[test]
    fn an_open_menu_and_a_waiting_click_are_noticed() {
        let test = || {
            // SAFETY: valid or null arguments, and every handle belongs to this thread.
            unsafe {
                // A desktop of its own, so nothing shows up on the screen.
                let name = w!("chippy-test");
                let desktop =
                    CreateDesktopW(name, ptr::null(), ptr::null(), 0, GENERIC_ALL, ptr::null());
                assert!(!desktop.is_null());
                assert_ne!(SetThreadDesktop(desktop), 0);
                let (none, module) = (ptr::null_mut(), ptr::null_mut());
                let class = w!("STATIC");
                let window = CreateWindowExW(
                    0,
                    class,
                    name,
                    WS_POPUP,
                    0,
                    0,
                    10,
                    10,
                    none,
                    ptr::null_mut(),
                    module,
                    ptr::null(),
                );
                assert!(!window.is_null());
                assert!(!is_menu_in_use());

                let menu = CreatePopupMenu();
                assert_ne!(AppendMenuW(menu, MF_STRING, 1000, w!("Pause sync")), 0);
                assert_ne!(SetTimer(window, 1, 50, Some(look_and_close)), 0);
                // Returns once the menu has closed.
                TrackPopupMenu(menu, 0, 0, 0, 0, window, ptr::null());
                KillTimer(window, 1);
                assert!(WAS_NOTICED.load(Ordering::Relaxed));
                assert!(!is_menu_in_use());

                assert_ne!(PostMessageW(window, WM_COMMAND, 1000, 0), 0);
                assert!(is_menu_in_use());
                DestroyMenu(menu);
                DestroyWindow(window);
            }
        };
        thread::spawn(test).join().unwrap();
    }
}

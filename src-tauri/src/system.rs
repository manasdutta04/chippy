//! Small things each system does its own way.

/// What the UI calls the system it runs on.
pub const PLATFORM: &str = if cfg!(target_os = "macos") {
    "macos"
} else {
    "windows"
};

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

/// Whether Chippy starts when the user logs in.
pub fn starts_at_login(app: &tauri::AppHandle) -> bool {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().unwrap_or(false)
}

/// Returns how it is afterwards.
pub fn set_start_at_login(app: &tauri::AppHandle, enabled: bool) -> bool {
    use tauri_plugin_autostart::ManagerExt;
    let launcher = app.autolaunch();
    let result = if enabled {
        launcher.enable()
    } else {
        launcher.disable()
    };
    if let Err(error) = result {
        tracing::warn!(%error, "could not change starting at login");
    }
    starts_at_login(app)
}

/// A page of the system's own settings that Chippy can only point to.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SystemSetting {
    Clipboard,
    Accessibility,
    Firewall,
}

/// Opens the page where the user can allow what Chippy needs. Chippy changes nothing there.
#[tauri::command]
pub fn open_system_settings(setting: SystemSetting) {
    use std::process::Command;
    #[cfg(target_os = "macos")]
    let started = {
        // What stands in the way of finding laptops on a Mac is the permission for the local
        // network, not a firewall.
        let page = match setting {
            SystemSetting::Clipboard => "Privacy",
            SystemSetting::Accessibility => "Privacy_Accessibility",
            SystemSetting::Firewall => "Privacy_LocalNetwork",
        };
        let address = format!("x-apple.systempreferences:com.apple.preference.security?{page}");
        Command::new("/usr/bin/open").arg(address).spawn()
    };
    #[cfg(not(target_os = "macos"))]
    let started = match setting {
        SystemSetting::Firewall => {
            // By its full path, so that nothing else called "control" can be started.
            let folder = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
            Command::new(format!("{folder}\\System32\\control.exe"))
                .args([
                    "/name",
                    "Microsoft.WindowsFirewall",
                    "/page",
                    "pageConfigureApps",
                ])
                .spawn()
        }
        // Windows has no setting for these.
        SystemSetting::Clipboard | SystemSetting::Accessibility => return,
    };
    if let Err(error) = started {
        tracing::warn!(%error, "could not open the system's settings");
    }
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

/// Tells the web view of a hidden window that it may give memory back, or that it is needed
/// again. Windows then keeps less of it in use. Only for the main thread.
#[cfg(windows)]
pub fn rest(window: &tauri::WebviewWindow, is_resting: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        ICoreWebView2_19,
    };
    use windows_core::Interface;
    let level = if is_resting {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
    } else {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
    };
    let asked = window.with_webview(move |webview| {
        // SAFETY: the controller belongs to a window that exists, and this is its thread.
        let result = unsafe {
            let core = webview.controller().CoreWebView2();
            let core = core.and_then(|core| core.cast::<ICoreWebView2_19>());
            core.and_then(|core| core.SetMemoryUsageTargetLevel(level))
        };
        // An older web view does not know this. It then keeps what it has.
        if result.is_err() {
            tracing::info!("the web view cannot be told to rest");
        }
    });
    if let Err(error) = asked {
        tracing::warn!(%error, "could not reach the web view");
    }
}

/// Only Windows has a way to ask.
#[cfg(not(windows))]
pub fn rest(_: &tauri::WebviewWindow, _: bool) {}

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

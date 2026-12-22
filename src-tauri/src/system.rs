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

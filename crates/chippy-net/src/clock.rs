//! A clock that keeps counting while the laptop sleeps.
//!
//! `std::time::Instant` stops during sleep on macOS, which would make a clip copied last
//! night look seconds old. The time of day is no use either, because it can be changed.

use std::time::Duration;

use chippy_core::Time;

#[cfg(windows)]
pub fn now() -> Time {
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;
    // SAFETY: no preconditions. Includes time spent asleep or hibernating.
    Time(Duration::from_millis(unsafe { GetTickCount64() }))
}

#[cfg(unix)]
pub fn now() -> Time {
    // On macOS this one counts through sleep. On Linux, used only for tests, that is BOOTTIME.
    #[cfg(target_os = "macos")]
    const CLOCK: libc::clockid_t = libc::CLOCK_MONOTONIC_RAW;
    #[cfg(not(target_os = "macos"))]
    const CLOCK: libc::clockid_t = libc::CLOCK_BOOTTIME;

    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `time` is valid for writes. The call cannot fail for a clock that exists.
    unsafe { libc::clock_gettime(CLOCK, &mut time) };
    let seconds = u64::try_from(time.tv_sec).unwrap_or(0);
    let nanos = u32::try_from(time.tv_nsec).unwrap_or(0);
    Time(Duration::new(seconds, nanos))
}

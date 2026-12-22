//! Moves a test away from the clipboard of the person running it.

use std::ptr;

use windows_sys::{
    Win32::{
        Foundation::GENERIC_ALL,
        System::StationsAndDesktops::{
            CreateDesktopW, CreateWindowStationW, GetProcessWindowStation,
            GetUserObjectInformationW, SetProcessWindowStation, UOI_NAME,
        },
    },
    w,
};

pub fn leave_the_users_clipboard() {
    // SAFETY: plain calls with valid or null arguments. The handles live as long as the process.
    unsafe {
        // Windows returns the same station for every unnamed request in one login, so the
        // clipboard may still hold text from an earlier run. It is never the desktop's.
        let station = CreateWindowStationW(ptr::null(), 0, GENERIC_ALL, ptr::null());
        assert!(!station.is_null(), "could not create a window station");
        assert_ne!(SetProcessWindowStation(station), 0);
        let mut name = [0u16; 64];
        let size = u32::try_from(size_of_val(&name)).unwrap();
        let known = GetUserObjectInformationW(
            GetProcessWindowStation(),
            UOI_NAME,
            name.as_mut_ptr().cast(),
            size,
            ptr::null_mut(),
        );
        assert_ne!(known, 0, "could not tell which clipboard this is");
        let name = String::from_utf16_lossy(&name);
        assert!(!name.starts_with("WinSta0"), "this is the user's clipboard");
        let desktop = CreateDesktopW(
            w!("Default"),
            ptr::null(),
            ptr::null(),
            0,
            GENERIC_ALL,
            ptr::null(),
        );
        assert!(!desktop.is_null(), "could not create a desktop");
    }
}

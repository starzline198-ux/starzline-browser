//! Notices when a folder on screen changes.
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects, WaitForSingleObject};
use windows::core::HSTRING;

/// Stops watching when dropped.
pub struct Watch(isize);
impl Drop for Watch { fn drop(&mut self) { let _ = unsafe { SetEvent(HANDLE(self.0 as *mut _)) }; } }

pub fn drive_kind(p: &Path) -> u32 { let root = p.ancestors().last().unwrap_or(p); unsafe { GetDriveTypeW(&HSTRING::from(root.as_os_str())) } }
const REMOVABLE: u32 = 2;

/// Calls `f` on another thread shortly after something in the folder changes.
pub fn start(p: PathBuf, f: impl Fn() + Send + 'static) -> Option<Watch> {
    let stop = unsafe { CreateEventW(None, true, false, None) }.ok()?.0 as isize;
    let run = move || unsafe {
        let stop = HANDLE(stop as *mut _);
        // holding a memory stick's folder open would stop it being ejected, so those are looked at now and then instead
        let hold = if drive_kind(&p) == REMOVABLE { None } else { FindFirstChangeNotificationW(&HSTRING::from(p.as_os_str()), false, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_ATTRIBUTES).ok() };
        if let Some(h) = hold { loop { if WaitForMultipleObjects(&[stop, h], false, INFINITE).0 != WAIT_OBJECT_0.0 + 1 { break } if WaitForSingleObject(stop, 180) != WAIT_TIMEOUT { break } if FindNextChangeNotification(h).is_err() { break } f() } let _ = FindCloseChangeNotification(h); }
        else { let look = || std::fs::metadata(&p).and_then(|m| m.modified()).ok(); let mut was = look(); while WaitForSingleObject(stop, 2000) == WAIT_TIMEOUT { let now = look(); if now != was { was = now; f() } } }
        let _ = CloseHandle(stop);
    };
    std::thread::Builder::new().stack_size(256 << 10).spawn(run).ok()?; Some(Watch(stop))
}

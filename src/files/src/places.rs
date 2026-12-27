//! The folders everybody has, and the drives.
use crate::events::{Event, fire};
use crate::exec;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::*;
use windows::core::{GUID, HSTRING};

#[derive(Clone)]
pub struct Known { pub name: &'static str, pub icon: &'static str, pub path: PathBuf }
#[derive(Clone, PartialEq, Debug)]
pub struct Drive { pub path: PathBuf, pub name: String, pub total: u64, pub free: u64 }
thread_local! { static KNOWN: Rc<Vec<Known>> = Rc::new(find()); static DRIVES: RefCell<Rc<Vec<Drive>>> = RefCell::default(); }

fn folder(id: &GUID) -> Option<PathBuf> { unsafe { let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?; let s = p.to_string().ok(); CoTaskMemFree(Some(p.0.cast())); s.map(PathBuf::from) } }
fn find() -> Vec<Known> { [("Desktop", "monitor", FOLDERID_Desktop), ("Downloads", "download", FOLDERID_Downloads), ("Documents", "file-text", FOLDERID_Documents), ("Pictures", "image", FOLDERID_Pictures), ("Music", "music", FOLDERID_Music), ("Videos", "video", FOLDERID_Videos)].into_iter().filter_map(|(name, icon, id)| folder(&id).map(|path| Known { name, icon, path })).collect() }
pub fn known() -> Rc<Vec<Known>> { KNOWN.with(Rc::clone) }
pub fn profile() -> PathBuf { folder(&FOLDERID_Profile).unwrap_or_else(|| PathBuf::from(r"C:\")) }
pub fn drives() -> Rc<Vec<Drive>> { DRIVES.with(|d| d.borrow().clone()) }

/// Looks at the drives again. Away from the interface, because a sleeping disk or a lost network drive takes seconds to answer.
pub fn look() { exec::spawn(async { if let Some(l) = exec::background(read).await && *drives() != l { DRIVES.with(|d| *d.borrow_mut() = Rc::new(l)); fire(Event::Drives) } }) }
fn read() -> Vec<Drive> {
    let bits = unsafe { GetLogicalDrives() }; (0..26).filter(|i| bits & 1 << i != 0).filter_map(|i| unsafe {
        let letter = (b'A' + i as u8) as char; let root = format!("{letter}:\\"); let r = HSTRING::from(&root); let kind = GetDriveTypeW(&r); let mut label = [0u16; 261]; let ok = GetVolumeInformationW(&r, Some(&mut label), None, None, None, None).is_ok(); if !ok && matches!(kind, 2 | 5) { return None } // an empty card reader or disc drive
        let label = String::from_utf16_lossy(&label).trim_end_matches('\0').to_string(); let label = if !label.is_empty() { label } else { match kind { 2 => "USB drive", 4 => "Network drive", 5 => "Disc", _ => "Local disk" }.into() }; let (mut free, mut total) = (0, 0); let _ = GetDiskFreeSpaceExW(&r, Some(&mut free), Some(&mut total), None); Some(Drive { path: root.into(), name: format!("{label} ({letter}:)"), total, free })
    }).collect()
}

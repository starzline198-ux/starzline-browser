//! Copying and cutting files the way every Windows program understands, so they can be pasted in File Explorer and back.
use crate::core::paths::log;
use crate::ops;
use std::cell::RefCell;
use std::path::PathBuf;
use windows::Win32::System::Com::{CoTaskMemFree, DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL};
use windows::Win32::System::DataExchange::{GetClipboardSequenceNumber, IsClipboardFormatAvailable, RegisterClipboardFormatW};
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::*;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::core::{HSTRING, Result, w};

thread_local! {
    /// What was last cut here, and the clipboard's count at the time. Shown faded until something else is copied.
    static CUT: RefCell<(u32, Vec<PathBuf>)> = const { RefCell::new((0, vec![])) };
    /// Tests use this instead, because the real clipboard belongs to the person at the PC.
    static PRETEND: RefCell<Option<(Vec<PathBuf>, bool)>> = const { RefCell::new(None) };
}

/// Files in the form Windows passes them between programs.
pub fn data(l: &[PathBuf]) -> Result<IDataObject> { unsafe { array(l)?.BindToHandler(None, &BHID_DataObject) } }
pub fn array(l: &[PathBuf]) -> Result<IShellItemArray> { unsafe {
    let mut ids: Vec<*const ITEMIDLIST> = vec![]; let mut wrong = None; for p in l { let mut i = std::ptr::null_mut(); match SHParseDisplayName(&HSTRING::from(p.as_os_str()), None, &mut i, 0, None) { Ok(()) => ids.push(i), Err(e) => wrong = Some(e) } }
    let r = if ids.is_empty() { Err(wrong.unwrap_or_else(windows::core::Error::empty)) } else { SHCreateShellItemArrayFromIDLists(&ids) }; for i in ids { CoTaskMemFree(Some(i.cast())) } r
} }
fn effect_format() -> FORMATETC { FORMATETC { cfFormat: unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) } as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 } }

pub fn put(l: &[PathBuf], cut: bool) -> bool {
    if l.is_empty() { return false } if ops::testing() { PRETEND.with(|p| *p.borrow_mut() = Some((l.to_vec(), cut))); CUT.with(|c| *c.borrow_mut() = (count(), if cut { l.to_vec() } else { vec![] })); return true }
    let go = || -> Result<()> { unsafe {
        let d = data(l)?; let g = GlobalAlloc(GMEM_MOVEABLE, 4)?; let p = GlobalLock(g) as *mut u32; if !p.is_null() { *p = if cut { DROPEFFECT_MOVE.0 } else { DROPEFFECT_COPY.0 | DROPEFFECT_LINK.0 }; let _ = GlobalUnlock(g); }
        d.SetData(&effect_format(), &STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: g }, pUnkForRelease: Default::default() }, true)?; OleSetClipboard(&d)
    } };
    match go() { Ok(()) => { CUT.with(|c| *c.borrow_mut() = (count(), if cut { l.to_vec() } else { vec![] })); true } Err(e) => { log(format!("Copying: {e}")); false } }
}
fn count() -> u32 { if ops::testing() { 1 } else { unsafe { GetClipboardSequenceNumber() } } }
pub fn cut() -> Vec<PathBuf> { CUT.with(|c| { let c = c.borrow(); if c.0 == count() { c.1.clone() } else { vec![] } }) }
pub fn has() -> bool { if ops::testing() { return PRETEND.with(|p| p.borrow().is_some()) } unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok() } }
/// The files waiting to be pasted, and whether they should move rather than be copied.
pub fn take() -> Option<(Vec<PathBuf>, bool)> {
    if ops::testing() { return PRETEND.with(|p| p.borrow().clone()) } let d = unsafe { OleGetClipboard() }.ok()?; let l = files(&d); if l.is_empty() { return None }
    let cut = unsafe { d.GetData(&effect_format()) }.ok().is_some_and(|mut m| unsafe { let g = m.u.hGlobal; let p = GlobalLock(g) as *const u32; let v = if p.is_null() { 0 } else { *p }; let _ = GlobalUnlock(g); ReleaseStgMedium(&mut m); v & DROPEFFECT_MOVE.0 != 0 && v & DROPEFFECT_COPY.0 == 0 }); Some((l, cut))
}
/// After moving cut files there's nothing left to paste.
pub fn used_up() { CUT.with(|c| c.borrow_mut().1.clear()); if ops::testing() { PRETEND.with(|p| *p.borrow_mut() = None) } else { let _ = unsafe { OleSetClipboard(None) }; } }
/// Keeps what was copied available after this program closes.
pub fn keep() { if !ops::testing() { let _ = unsafe { OleFlushClipboard() }; } }

/// The real files among whatever is being dropped or pasted.
pub fn files(d: &IDataObject) -> Vec<PathBuf> { unsafe {
    let ask = FORMATETC { cfFormat: CF_HDROP.0, ..effect_format() }; let Ok(mut m) = d.GetData(&ask) else { return vec![] }; let h = HDROP(m.u.hGlobal.0); let n = DragQueryFileW(h, u32::MAX, None); let mut out = vec![];
    for i in 0..n { let len = DragQueryFileW(h, i, None) as usize; let mut b = vec![0u16; len + 1]; let got = DragQueryFileW(h, i, Some(&mut b)) as usize; use std::os::windows::ffi::OsStringExt; out.push(PathBuf::from(std::ffi::OsString::from_wide(&b[..got]))) } ReleaseStgMedium(&mut m); out
} }

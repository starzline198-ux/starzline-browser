//! Icons and small previews. Windows makes them, on two threads of our own because it can take a while, newest request first.
use crate::core::favicons::Picture;
use crate::events::{Event, fire};
use crate::exec;
use crate::list::Entry;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Condvar, Mutex, Once};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Shell::*;
use windows::core::HSTRING;

struct Job { key: String, path: PathBuf, size: i32, preview: bool }
static QUEUE: Mutex<Vec<Job>> = Mutex::new(vec![]);
static WAKE: Condvar = Condvar::new();
/// None while it's being fetched, or when there's nothing to show.
struct Kept { pic: Option<Rc<Picture>>, used: u64 }
thread_local! { static CACHE: RefCell<HashMap<String, Kept>> = RefCell::default(); static CLOCK: Cell<u64> = const { Cell::new(0) }; static TOLD: Cell<bool> = const { Cell::new(false) }; }
/// Pictures are let go, oldest first, once they take more than this.
const MOST: usize = 36 << 20;

/// The icon for a file. If it isn't ready it's fetched, and the window is drawn again when it comes.
pub fn icon(e: &Entry, size: i32) -> Option<Rc<Picture>> {
    let end = e.ending(); let size = if size <= 48 { 48 } else { 192 };
    // programs, shortcuts and some folders have an icon of their own; everything else looks like the others of its kind
    let own = if e.dir { e.attrs & (FILE_ATTRIBUTE_READONLY.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0 } else { matches!(end.as_str(), "exe" | "ico" | "msi" | "lnk" | "url" | "cpl" | "scr" | "appref-ms") } && !e.online();
    let key = if own { format!("{size}|{}|{}", e.time, e.path.to_string_lossy()) } else if e.dir { format!("{size}|folder") } else { format!("{size}|*.{end}") }; get(key, || Job { key: String::new(), path: e.path.clone(), size, preview: false })
}
pub fn place(p: &Path, size: i32) -> Option<Rc<Picture>> { let size = if size <= 48 { 48 } else { 192 }; get(format!("{size}|place|{}", p.to_string_lossy()), || Job { key: String::new(), path: p.into(), size, preview: false }) }
/// A small picture of what's in the file. Never for files kept online, because looking would download them.
pub fn preview(e: &Entry, size: i32) -> Option<Rc<Picture>> {
    if e.dir || e.online() || !matches!(e.ending().as_str(), "png" | "jpg" | "jpeg" | "jfif" | "gif" | "bmp" | "webp" | "heic" | "heif" | "avif" | "tif" | "tiff" | "svg" | "psd" | "raw" | "cr2" | "nef" | "arw" | "dng" | "mp4" | "mov" | "mkv" | "avi" | "webm" | "wmv" | "m4v" | "pdf") { return None }
    get(format!("{size}|p|{}|{}", e.time, e.path.to_string_lossy()), || Job { key: String::new(), path: e.path.clone(), size, preview: true })
}
fn get(key: String, job: impl FnOnce() -> Job) -> Option<Rc<Picture>> {
    let now = CLOCK.with(|c| { c.set(c.get() + 1); c.get() }); if let Some(p) = CACHE.with(|c| c.borrow_mut().get_mut(&key).map(|k| { k.used = now; k.pic.clone() })) { return p }
    CACHE.with(|c| c.borrow_mut().insert(key.clone(), Kept { pic: None, used: now })); workers();
    // someone scrolling fast leaves the oldest requests behind; they're asked for again if they come back into view
    let dropped: Vec<String> = { let mut q = QUEUE.lock().unwrap(); q.push(Job { key, ..job() }); let extra = q.len().saturating_sub(240); q.drain(..extra).map(|j| j.key).collect() }; if !dropped.is_empty() { CACHE.with(|c| { let mut c = c.borrow_mut(); for k in dropped { c.remove(&k); } }) } WAKE.notify_one(); None
}
fn arrived(key: String, p: Option<Picture>) {
    CACHE.with(|c| { let mut c = c.borrow_mut(); let used = CLOCK.get(); c.insert(key, Kept { pic: p.map(Rc::new), used }); let weigh = |k: &Kept| k.pic.as_ref().map_or(0, |p| p.bgra.len()); let mut total: usize = c.values().map(weigh).sum();
        if total > MOST || c.len() > 6000 { let mut old: Vec<_> = c.iter().map(|(k, v)| (v.used, k.clone())).collect(); old.sort(); for (_, k) in old { if total <= MOST * 3 / 4 && c.len() <= 4000 { break } if let Some(v) = c.remove(&k) { total -= weigh(&v) } } } });
    if !TOLD.replace(true) { exec::after(30, || { TOLD.set(false); fire(Event::Icons) }); }
}
pub fn forget() { CACHE.with(|c| c.borrow_mut().clear()) }

fn workers() { static ONCE: Once = Once::new(); ONCE.call_once(|| for _ in 0..2 { let _ = std::thread::Builder::new().stack_size(2 << 20).spawn(|| { let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }; loop { let j = { let mut q = QUEUE.lock().unwrap(); loop { if let Some(j) = q.pop() { break j } q = WAKE.wait(q).unwrap() } }; let p = std::panic::catch_unwind(|| load(&j)).ok().flatten(); exec::send(move || arrived(j.key, p)) } }); }) }
/// Windows keeps one shared list of icons and hands out blanks when it's asked from several threads at once.
static ONE: Mutex<()> = Mutex::new(());
fn load(j: &Job) -> Option<Picture> { unsafe {
    let _one = (!j.preview).then(|| ONE.lock().unwrap_or_else(|e| e.into_inner())); let size = SIZE { cx: j.size, cy: j.size };
    let ask = || -> windows::core::Result<HBITMAP> { let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(j.path.as_os_str()), None)?; f.GetImage(size, if j.preview { SIIGBF_THUMBNAILONLY | SIIGBF_RESIZETOFIT } else { SIIGBF_ICONONLY }) };
    if let Ok(b) = ask() { let p = dots(b, true); let _ = DeleteObject(b.into()); if p.is_some() { return p } } if j.preview { None } else { by_name(&j.path) }
} }
/// Goes by the name alone, for files that are already gone.
fn by_name(p: &Path) -> Option<Picture> { unsafe {
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO}; let mut i = SHFILEINFOW::default(); let name = p.file_name().map(HSTRING::from).unwrap_or_else(|| "file".into()); if SHGetFileInfoW(&name, FILE_ATTRIBUTE_NORMAL, Some(&mut i), size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES) == 0 { return None }
    let mut n = ICONINFO::default(); let p = if GetIconInfo(i.hIcon, &mut n).is_ok() { let p = dots(n.hbmColor, false); let _ = DeleteObject(n.hbmColor.into()); let _ = DeleteObject(n.hbmMask.into()); p } else { None }; let _ = DestroyIcon(i.hIcon); p
} }
/// Copies a Windows bitmap out. `ready` says its colours are already multiplied by how solid they are.
fn dots(b: HBITMAP, ready: bool) -> Option<Picture> { unsafe {
    let mut m = BITMAP::default(); if GetObjectW(b.into(), size_of::<BITMAP>() as i32, Some((&raw mut m).cast())) == 0 { return None } let (w, h) = (m.bmWidth, m.bmHeight.abs()); if w <= 0 || h <= 0 || w > 1024 || h > 1024 { return None }
    let mut i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() }; let mut v = vec![0u8; (w * h * 4) as usize]; let dc = GetDC(None); let n = GetDIBits(dc, b, 0, h as u32, Some(v.as_mut_ptr().cast()), &mut i, DIB_RGB_COLORS); ReleaseDC(None, dc); if n == 0 { return None }
    let clear = v.as_chunks::<4>().0.iter().all(|c| c[3] == 0); for c in v.as_chunks_mut::<4>().0 { if clear { c[3] = 255 } else if !ready { for k in 0..3 { c[k] = (c[k] as u32 * c[3] as u32 / 255) as u8 } } } Some(Picture { w: w as u32, h: h as u32, bgra: v })
} }

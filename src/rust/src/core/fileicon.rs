//! The icons Windows itself shows for files. Fetched away from the interface, because Windows can take a while.
use super::favicons::{Picture, base64};
use crate::events::{Event, fire};
use crate::exec;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};
use windows::core::{HSTRING, Result};

thread_local! { static CACHE: RefCell<HashMap<String, Option<Rc<Picture>>>> = RefCell::default(); }

fn ending(path: &str) -> String { Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() }
/// Programs carry their own icon. Everything else looks like the others of its kind, so one answer does for all.
fn own(path: &str) -> bool { matches!(ending(path).as_str(), "exe" | "ico" | "msi" | "lnk") && Path::new(path).is_file() }
fn key(path: &str) -> String { if own(path) { path.to_lowercase() } else { format!("*.{}", ending(path)) } }

/// The icon if it's ready. If not, it's fetched and the downloads are drawn again.
pub fn get(path: &str) -> Option<Rc<Picture>> {
    let k = key(path); if let Some(p) = CACHE.with(|c| c.borrow().get(&k).cloned()) { return p } let p = path.to_string(); CACHE.with(|c| c.borrow_mut().insert(k, None)); exec::spawn(async move { if fetch(&p).await.is_some() { fire(Event::Downloads) } }); None
}
pub async fn fetch(path: &str) -> Option<Rc<Picture>> {
    let k = key(path); if let Some(Some(p)) = CACHE.with(|c| c.borrow().get(&k).cloned()) { return Some(p) } let (p, exact) = (path.to_string(), own(path)); let made = exec::background(move || load(&p, exact || Path::new(&p).is_file())).await.flatten().map(Rc::new); CACHE.with(|c| { let mut c = c.borrow_mut(); if c.len() > 300 { c.clear() } c.insert(k, made.clone()) }); made
}
/// For the downloads page. A plain bitmap, which every engine can show and needs no encoder.
pub fn data_url(p: &Picture) -> String {
    let (size, head) = (p.bgra.len() as u32, 14 + 108u32); let mut b: Vec<u8> = Vec::with_capacity((head + size) as usize); b.extend(b"BM"); b.extend((head + size).to_le_bytes()); b.extend(0u32.to_le_bytes()); b.extend(head.to_le_bytes());
    b.extend(108u32.to_le_bytes()); b.extend((p.w as i32).to_le_bytes()); b.extend((-(p.h as i32)).to_le_bytes()); b.extend(1u16.to_le_bytes()); b.extend(32u16.to_le_bytes()); b.extend(3u32.to_le_bytes()); b.extend(size.to_le_bytes()); b.extend([0; 16]); for m in [0x00FF_0000u32, 0xFF00, 0xFF, 0xFF00_0000] { b.extend(m.to_le_bytes()) } b.extend(0x7352_4742u32.to_le_bytes()); b.extend([0; 48]);
    for c in p.bgra.as_chunks::<4>().0 { let a = c[3] as u32; let up = |v: u8| if a == 0 { 0 } else { (v as u32 * 255 / a).min(255) as u8 }; b.extend([up(c[0]), up(c[1]), up(c[2]), c[3]]) } format!("data:image/bmp;base64,{}", base64(&b))
}

/// Windows keeps one shared list of icons and hands out blanks when it's asked from several threads at once, so it's asked one at a time.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn load(path: &str, exact: bool) -> Option<Picture> { unsafe {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok(); let p = if exact { from_file(path) } else { None }.or_else(|| from_kind(path).ok().flatten()); if started { CoUninitialize() } p
} }
fn from_file(path: &str) -> Option<Picture> { unsafe { let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?; let b = f.GetImage(SIZE { cx: 64, cy: 64 }, SIIGBF_ICONONLY).ok()?; let p = dots(b, true); let _ = DeleteObject(b.into()); p } }
/// Goes by the name alone, so it works before the file is there and never opens it.
fn from_kind(path: &str) -> Result<Option<Picture>> { unsafe {
    let mut i = SHFILEINFOW::default(); let name = Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into()); SHGetFileInfoW(&HSTRING::from(name), FILE_ATTRIBUTE_NORMAL, Some(&mut i), size_of::<SHFILEINFOW>() as u32, SHGFI_SYSICONINDEX | SHGFI_USEFILEATTRIBUTES);
    let l: IImageList = SHGetImageList(SHIL_EXTRALARGE as i32)?; let icon = l.GetIcon(i.iIcon, ILD_TRANSPARENT.0)?; let mut n = ICONINFO::default(); let got = GetIconInfo(icon, &mut n); let p = if got.is_ok() { dots(n.hbmColor, false) } else { None }; let _ = DeleteObject(n.hbmColor.into()); let _ = DeleteObject(n.hbmMask.into()); let _ = DestroyIcon(icon); Ok(p)
} }
/// Copies a Windows bitmap out. `ready` says its colours are already multiplied by how solid they are.
fn dots(b: HBITMAP, ready: bool) -> Option<Picture> { unsafe {
    let mut m = BITMAP::default(); if GetObjectW(b.into(), size_of::<BITMAP>() as i32, Some((&raw mut m).cast())) == 0 { return None } let (w, h) = (m.bmWidth, m.bmHeight.abs()); if w <= 0 || h <= 0 || w > 512 || h > 512 { return None }
    let mut i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() }; let mut v = vec![0u8; (w * h * 4) as usize]; let dc = GetDC(None); let n = GetDIBits(dc, b, 0, h as u32, Some(v.as_mut_ptr().cast()), &mut i, DIB_RGB_COLORS); ReleaseDC(None, dc); if n == 0 { return None }
    let clear = v.as_chunks::<4>().0.iter().all(|c| c[3] == 0); for c in v.as_chunks_mut::<4>().0 { if clear { c[3] = 255 } else if !ready { for k in 0..3 { c[k] = (c[k] as u32 * c[3] as u32 / 255) as u8 } } } Some(Picture { w: w as u32, h: h as u32, bgra: v })
} }

#[cfg(test)]
mod tests {
    #[test] fn windows_gives_icons_by_kind_and_for_programs() {
        for n in ["report.pdf", "song.mp3", "photo.png", "things.zip", "no-ending"] { let p = super::load(n, false).unwrap_or_else(|| panic!("no icon for {n}")); assert!(p.w >= 32 && p.bgra.chunks(4).any(|c| c[3] > 0), "{n}") }
        let exe = r"C:\Windows\explorer.exe"; assert!(super::own(exe)); let p = super::load(exe, true).unwrap(); assert_eq!((p.w, p.h), (64, 64)); assert!(super::data_url(&p).starts_with("data:image/bmp;base64,Qk")); assert_eq!(super::key("C:/a/One.PDF"), super::key("D:/two.pdf"));
    }
}

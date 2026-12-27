//! Site icons: one PNG per site on disk, up to 64 pixels wide, and a short list of decoded ones in memory.
use super::{omnibox::host_of, paths, say};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Security::Cryptography::{BCRYPT_SHA1_ALG_HANDLE, BCryptHash};
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};

/// Pixels as blue, green, red, alpha with alpha already multiplied in, which is what drawing needs.
pub struct Picture { pub w: u32, pub h: u32, pub bgra: Vec<u8> }

#[derive(Default)]
struct Cache { map: HashMap<String, Rc<Picture>>, order: VecDeque<String> }
thread_local! { static CACHE: RefCell<Cache> = RefCell::default(); }

fn path_for(host: &str) -> PathBuf {
    let mut h = [0u8; 20]; let _ = unsafe { BCryptHash(BCRYPT_SHA1_ALG_HANDLE, None, host.as_bytes(), &mut h) };
    paths::favicons().join(h.iter().map(|b| format!("{b:02X}")).collect::<String>() + ".png")
}
/// The width kept on disk, enough for the tiles on the new tab page on a sharp screen.
pub const KEEP: u32 = 64;
/// The width an icon has in a tab on this screen, so it's scaled once, well, and then drawn dot for dot.
pub fn screen() -> u32 { (16 * unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() } / 96).clamp(16, KEEP) }
pub fn bytes(url: &str) -> Option<Vec<u8>> { let h = host_of(url); if h.is_empty() { return None } std::fs::read(path_for(&h)).ok() }
pub fn get(url: &str) -> Option<Rc<Picture>> {
    let h = host_of(url); if h.is_empty() || url.starts_with("starzline:") { return None }
    if let Some(p) = CACHE.with(|c| c.borrow().map.get(&h).cloned()) { return Some(p) }
    Some(remember(h, icon(&bytes(url)?, screen())?))
}
fn remember(h: String, p: Picture) -> Rc<Picture> {
    let p = Rc::new(p);
    CACHE.with(|c| { let mut c = c.borrow_mut(); if c.map.insert(h.clone(), p.clone()).is_none() { c.order.push_back(h) } while c.order.len() > 150 { if let Some(o) = c.order.pop_front() { c.map.remove(&o); } } }); p
}
pub fn store(url: &str, png: &[u8]) -> Option<Rc<Picture>> {
    let h = host_of(url); if h.is_empty() { return icon(png, screen()).map(Rc::new) }
    let _ = write_png(&path_for(&h), &icon(png, KEEP)?); Some(remember(h, icon(png, screen())?))
}
pub fn clear() {
    CACHE.with(|c| *c.borrow_mut() = Cache::default());
    for f in std::fs::read_dir(paths::favicons()).into_iter().flatten().flatten() { let _ = std::fs::remove_file(f.path()); }
}

fn write_png(to: &std::path::Path, p: &Picture) -> windows::core::Result<()> { unsafe {
    let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?; let b = f.CreateBitmapFromMemory(p.w, p.h, &GUID_WICPixelFormat32bppPBGRA, p.w * 4, &p.bgra)?;
    let conv = f.CreateFormatConverter()?; conv.Initialize(&b, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
    let s = f.CreateStream()?; s.InitializeFromFilename(&windows::core::HSTRING::from(to), GENERIC_WRITE.0)?; let e = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?; e.Initialize(&s, WICBitmapEncoderNoCache)?;
    let mut o = None; e.CreateNewFrame(&mut o, std::ptr::null_mut())?; let o = o.ok_or(windows::Win32::Foundation::E_FAIL)?; o.Initialize(None)?; o.SetSize(p.w, p.h)?; let mut kind = GUID_WICPixelFormat32bppBGRA; o.SetPixelFormat(&mut kind)?; o.WriteSource(&conv, std::ptr::null())?; o.Commit()?; e.Commit()
} }

/// The bytes inside a `data:` address.
pub fn data_url(u: &str) -> Option<Vec<u8>> {
    let (kind, body) = u.strip_prefix("data:")?.split_once(',')?; let hex = |b: Option<&u8>| (*b? as char).to_digit(16).map(|d| d as u8);
    let b = body.as_bytes(); let mut plain = Vec::with_capacity(b.len()); let mut i = 0;
    while i < b.len() { if b[i] == b'%' && let (Some(x), Some(y)) = (hex(b.get(i + 1)), hex(b.get(i + 2))) { plain.push(x << 4 | y); i += 3 } else { plain.push(b[i]); i += 1 } }
    if kind.trim_end().ends_with(";base64") { unbase64(&plain) } else { Some(plain) }
}
pub fn unbase64(b: &[u8]) -> Option<Vec<u8>> {
    let (mut out, mut hold, mut n) = (Vec::with_capacity(b.len() * 3 / 4), 0u32, 0);
    for c in b { let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' | b'-' => 62, b'/' | b'_' => 63, b'=' => break, c if c.is_ascii_whitespace() => continue, _ => return None }; hold = hold << 6 | v as u32; n += 6; if n >= 8 { n -= 8; out.push((hold >> n) as u8) } }
    Some(out)
}
pub fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"; let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) { let v = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; for i in 0..4 { s.push(if i <= c.len() { A[(v >> (18 - 6 * i) & 63) as usize] as char } else { '=' }) } } s
}

/// An icon a page offers: its address, and how wide it says it is (0 when it doesn't say, 999 for a drawing that suits any size).
pub struct Offer { pub url: String, pub wide: u32 }
/// Best first: the smallest that's big enough, then ones that don't say, then the rest from the widest down.
pub fn rank(l: &mut Vec<Offer>) { l.sort_by_key(|o| if o.wide >= KEEP { (0, o.wide) } else if o.wide == 0 { (1, 0) } else { (2, KEEP - o.wide) }); let mut seen = std::collections::HashSet::new(); l.retain(|o| !o.url.is_empty() && seen.insert(o.url.clone())); }

/// Saves a photo as a JPEG no larger than `max` on its long side, so a 20-megapixel picture doesn't cost memory on every new tab. Runs on its own thread.
pub fn shrink(from: &std::path::Path, to: &std::path::Path, max: u32) -> Result<(), String> { unsafe {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED); let go = || -> windows::core::Result<()> {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?; let frame = f.CreateDecoderFromFilename(&windows::core::HSTRING::from(from), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?; let (mut w, mut h) = (0, 0); frame.GetSize(&mut w, &mut h)?; let k = (max as f64 / w.max(h) as f64).min(1.0); let (tw, th) = (((w as f64 * k) as u32).max(1), ((h as f64 * k) as u32).max(1));
        let scale = f.CreateBitmapScaler()?; scale.Initialize(&frame, tw, th, WICBitmapInterpolationModeFant)?; let conv = f.CreateFormatConverter()?; conv.Initialize(&scale, &GUID_WICPixelFormat24bppBGR, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let s = f.CreateStream()?; s.InitializeFromFilename(&windows::core::HSTRING::from(to), GENERIC_WRITE.0)?; let e = f.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?; e.Initialize(&s, WICBitmapEncoderNoCache)?; let mut o = None; e.CreateNewFrame(&mut o, std::ptr::null_mut())?; let o = o.ok_or(windows::Win32::Foundation::E_FAIL)?; o.Initialize(None)?; o.SetSize(tw, th)?; o.WriteSource(&conv, std::ptr::null())?; o.Commit()?; e.Commit()
    }; go().map_err(|_| "That picture couldn't be opened".into())
} }

/// Icons from websites have been through the page's process and come out as PNG. Nothing else from a website is opened here.
pub fn is_png(b: &[u8]) -> bool { b.starts_with(b"\x89PNG\r\n\x1a\n") }
fn icon(b: &[u8], max: u32) -> Option<Picture> { if is_png(b) { decode(b, max) } else { None } }
/// Decodes a picture with Windows' own decoder, no wider than `max`. An .ico file holds several sizes: the one that suits best is used.
pub fn decode(data: &[u8], max: u32) -> Option<Picture> {
    let go = || -> Result<Picture, String> {
        if data.is_empty() { return Err("empty".into()) }
        unsafe {
            let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(say)?;
            let s = f.CreateStream().map_err(say)?; s.InitializeFromMemory(data).map_err(say)?;
            let frame = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand).map_err(say)?;
            let size = |f: &IWICBitmapFrameDecode| { let (mut w, mut h) = (0, 0); f.GetSize(&mut w, &mut h).map(|_| w).unwrap_or(0) }; let ico = frame.GetContainerFormat().is_ok_and(|g| g == GUID_ContainerFormatIco);
            let mut all: Vec<_> = (0..if ico { frame.GetFrameCount().unwrap_or(1).min(32) } else { 1 }).filter_map(|i| frame.GetFrame(i).ok()).collect(); all.sort_by_key(|f| { let w = size(f); if w >= max { (0, w) } else { (1, u32::MAX - w) } });
            let frame = all.into_iter().next().ok_or("empty")?;
            let (mut w, mut h) = (0, 0); frame.GetSize(&mut w, &mut h).map_err(say)?; if w == 0 || h == 0 || w > 4096 || h > 4096 { return Err("odd size".into()) }
            let (tw, th) = if w > max { (max, (h * max / w).max(1)) } else { (w, h) };
            let scale = f.CreateBitmapScaler().map_err(say)?; scale.Initialize(&frame, tw, th, WICBitmapInterpolationModeFant).map_err(say)?;
            let conv = f.CreateFormatConverter().map_err(say)?; conv.Initialize(&scale, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).map_err(say)?;
            let mut out = vec![0u8; (tw * th * 4) as usize]; conv.CopyPixels(std::ptr::null(), tw * 4, &mut out).map_err(say)?;
            Ok(Picture { w: tw, h: th, bgra: out })
        }
    };
    go().ok()
}

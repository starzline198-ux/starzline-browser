//! Site icons: one small PNG per site on disk, and a short list of decoded ones in memory.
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
pub fn bytes(url: &str) -> Option<Vec<u8>> { let h = host_of(url); if h.is_empty() { return None } std::fs::read(path_for(&h)).ok() }
pub fn get(url: &str) -> Option<Rc<Picture>> {
    let h = host_of(url); if h.is_empty() || url.starts_with("starzline:") { return None }
    if let Some(p) = CACHE.with(|c| c.borrow().map.get(&h).cloned()) { return Some(p) }
    Some(remember(h, decode(&bytes(url)?, 32)?))
}
fn remember(h: String, p: Picture) -> Rc<Picture> {
    let p = Rc::new(p);
    CACHE.with(|c| { let mut c = c.borrow_mut(); if c.map.insert(h.clone(), p.clone()).is_none() { c.order.push_back(h) } while c.order.len() > 150 { if let Some(o) = c.order.pop_front() { c.map.remove(&o); } } }); p
}
pub fn store(url: &str, png: &[u8]) -> Option<Rc<Picture>> {
    let p = decode(png, 32)?; let h = host_of(url); if h.is_empty() { return Some(Rc::new(p)) }
    let _ = std::fs::write(path_for(&h), png); Some(remember(h, p))
}
pub fn clear() {
    CACHE.with(|c| *c.borrow_mut() = Cache::default());
    for f in std::fs::read_dir(paths::favicons()).into_iter().flatten().flatten() { let _ = std::fs::remove_file(f.path()); }
}

/// Saves a photo as a JPEG no larger than `max` on its long side, so a 20-megapixel picture doesn't cost memory on every new tab. Runs on its own thread.
pub fn shrink(from: &std::path::Path, to: &std::path::Path, max: u32) -> Result<(), String> { unsafe {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED); let go = || -> windows::core::Result<()> {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?; let frame = f.CreateDecoderFromFilename(&windows::core::HSTRING::from(from), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?; let (mut w, mut h) = (0, 0); frame.GetSize(&mut w, &mut h)?; let k = (max as f64 / w.max(h) as f64).min(1.0); let (tw, th) = (((w as f64 * k) as u32).max(1), ((h as f64 * k) as u32).max(1));
        let scale = f.CreateBitmapScaler()?; scale.Initialize(&frame, tw, th, WICBitmapInterpolationModeFant)?; let conv = f.CreateFormatConverter()?; conv.Initialize(&scale, &GUID_WICPixelFormat24bppBGR, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let s = f.CreateStream()?; s.InitializeFromFilename(&windows::core::HSTRING::from(to), GENERIC_WRITE.0)?; let e = f.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?; e.Initialize(&s, WICBitmapEncoderNoCache)?; let mut o = None; e.CreateNewFrame(&mut o, std::ptr::null_mut())?; let o = o.ok_or(windows::Win32::Foundation::E_FAIL)?; o.Initialize(None)?; o.SetSize(tw, th)?; o.WriteSource(&conv, std::ptr::null())?; o.Commit()?; e.Commit()
    }; go().map_err(|_| "That picture couldn't be opened".into())
} }

/// Decodes a picture with Windows' own decoder, no wider than `max`.
pub fn decode(data: &[u8], max: u32) -> Option<Picture> {
    let go = || -> Result<Picture, String> {
        if data.is_empty() { return Err("empty".into()) }
        unsafe {
            let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(say)?;
            let s = f.CreateStream().map_err(say)?; s.InitializeFromMemory(data).map_err(say)?;
            let frame = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand).and_then(|d| d.GetFrame(0)).map_err(say)?;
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

//! Questions that need an answer, and Windows' own file pickers.
use super::gfx::{Align, Rect, font, layout};
use super::popup::{Kind, Place, Popup};
use super::surface::{act, button_width};
use crate::core::wide;
use crate::exec::{Give, later};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, VK_RETURN};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
use windows::core::{HSTRING, Interface, PCWSTR};

/// Shows a question over the window and waits. Gives the label chosen, or None if it was closed. The main button is the one Enter presses.
pub async fn ask(owner: HWND, private: bool, title: &str, text: &str, buttons: &[(&'static str, bool)]) -> Option<&'static str> {
    let (g, l) = later(); let give: Rc<RefCell<Option<Give<&'static str>>>> = Rc::new(RefCell::new(Some(g))); let me: Rc<RefCell<Option<Rc<Popup>>>> = Default::default(); let mut r = RECT::default(); let _ = unsafe { GetWindowRect(owner, &mut r) };
    let pick = { let (give, me) = (give.clone(), me.clone()); Rc::new(move |b: &'static str| { if let Some(g) = give.borrow_mut().take() { g.give(b) } let p = me.borrow_mut().take(); if let Some(p) = p { p.close() } }) };
    let (title, text, all, choose) = (title.to_string(), text.to_string(), buttons.to_vec(), pick.clone());
    let p = Popup::open(owner, private, Kind::Dialog, Place::Middle, r, (owner, "dialog"), move |ui| {
        let w = 400.0; let t = layout(&title, font(16.0).bold(), w - 44.0, true, Align::Left); let c = ui.p.text; ui.draw_text(22.0, 20.0, &t, c); let h = t.size().1; ui.note(&title, Rect::new(22.0, 20.0, w - 44.0, h)); let mut y = 28.0 + h; let c = ui.p.text2; y += ui.para(&text, 22.0, y, w - 44.0, font(13.0).line(20.0), c) + 20.0;
        let mut x = w - 22.0; for (b, main) in all.iter().rev() { x -= button_width(b, *main); let (choose, b) = (choose.clone(), *b); ui.text_button(x, y, 30.0, *main, act(b, b, move || choose(b))); x -= 8.0 } ui.want(w, y + 50.0)
    })?;
    if let Some(main) = buttons.iter().find(|b| b.1).map(|b| b.0) { let pick = pick.clone(); let s = Rc::downgrade(&p); *p.keys.borrow_mut() = Some(Rc::new(move |k| { if k == VK_RETURN.0 && s.upgrade().is_some_and(|p| p.surface.focused().is_none()) { pick(main); return true } false })) }
    let _ = unsafe { EnableWindow(owner, false) }; let back = give.clone(); p.on_closed(move || { let _ = unsafe { EnableWindow(owner, true) }; back.borrow_mut().take(); }); *me.borrow_mut() = Some(p.clone()); p.show(); l.await
}

/// What each kind of file is called, and the endings it covers.
pub type Filters<'a> = &'a [(&'a str, &'a str)];
fn pick<T: Interface>(id: &windows::core::GUID, owner: Option<HWND>, start: &Path, filters: Filters, title: &str, more: impl Fn(&IFileDialog) -> windows::core::Result<()>) -> Option<PathBuf> { unsafe {
    let d: IFileDialog = CoCreateInstance::<_, T>(id, None, CLSCTX_INPROC_SERVER).ok()?.cast().ok()?; let words: Vec<_> = filters.iter().map(|f| (wide(f.0), wide(f.1))).collect(); let specs: Vec<_> = words.iter().map(|w| COMDLG_FILTERSPEC { pszName: PCWSTR(w.0.as_ptr()), pszSpec: PCWSTR(w.1.as_ptr()) }).collect(); if !specs.is_empty() { let _ = d.SetFileTypes(&specs); }
    if !title.is_empty() { let _ = d.SetTitle(&HSTRING::from(title)); } let folder = if start.is_dir() { Some(start) } else { start.parent() }; if let Some(f) = folder && let Ok(i) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(f.as_os_str()), None) { let _ = d.SetFolder(&i); }
    more(&d).ok()?; d.Show(owner).ok()?; let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?; let s = p.to_string().ok(); CoTaskMemFree(Some(p.0.cast())); s.map(PathBuf::from)
} }
pub fn save_file(owner: Option<HWND>, start: &Path, filters: Filters) -> Option<PathBuf> { pick::<IFileSaveDialog>(&FileSaveDialog, owner, start, filters, "", |d| unsafe { if let Some(e) = start.extension() { d.SetDefaultExtension(&HSTRING::from(e))? } d.SetFileName(&HSTRING::from(start.file_name().unwrap_or_default())) }) }
pub fn open_file(owner: Option<HWND>, filters: Filters, title: &str) -> Option<PathBuf> { pick::<IFileOpenDialog>(&FileOpenDialog, owner, Path::new(""), filters, title, |_| Ok(())) }
pub fn open_folder(owner: Option<HWND>, start: &Path, title: &str) -> Option<PathBuf> { pick::<IFileOpenDialog>(&FileOpenDialog, owner, start, &[], title, |d| unsafe { d.SetOptions(d.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM) }) }

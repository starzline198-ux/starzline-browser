//! Starting up, the list of windows, and the one running copy that folders opened from elsewhere go to.
use crate::core::{paths::{self, log}, settings};
use crate::list::tidy;
use crate::ui::{popup, tab::Place, theme, window::Window};
use crate::{clip, default, events, exec, ops, places, shell};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

thread_local! { static WINDOWS: RefCell<Vec<Rc<Window>>> = const { RefCell::new(vec![]) }; static UNDO: RefCell<Vec<ops::Undo>> = const { RefCell::new(vec![]) }; }
pub fn windows() -> Vec<Rc<Window>> { WINDOWS.with(|w| w.borrow().clone()) }
/// The window used last is kept at the end.
pub fn used(w: &Rc<Window>) { WINDOWS.with(|l| { let mut l = l.borrow_mut(); if let Some(i) = l.iter().position(|x| Rc::ptr_eq(x, w)) { let w = l.remove(i); l.push(w) } }) }
pub fn remember(u: ops::Undo) { UNDO.with(|l| { let mut l = l.borrow_mut(); l.push(u); if l.len() > 40 { l.remove(0); } }) }
pub fn undo_last() -> Option<ops::Undo> { UNDO.with(|l| l.borrow_mut().pop()) }
pub fn undo_name() -> Option<&'static str> { UNDO.with(|l| l.borrow().last().map(|u| u.what)) }

#[derive(Debug, PartialEq)]
pub enum Ask { /** Show this folder, or the start page. */ Folder(Option<PathBuf>), /** Show the folder this is in, with it picked out. */ Pick(PathBuf), /** Something only File Explorer can show, like Control Panel. */ Other(String) }
/// What another program wants when it asks for this. Files are only ever pointed out, never opened.
pub fn meaning(s: &str) -> Ask {
    let s = s.trim().trim_matches('"').trim(); let low = s.to_lowercase(); if s.is_empty() || low.contains("{20d04fe0-3aea-1069-a2d8-08002b30309d}") && !low.contains("}\\") || low == "shell:mycomputerfolder" { return Ask::Folder(None) }
    if low.starts_with("shell:") || s.starts_with("::") { return Ask::Other(s.into()) } let p = tidy(s); if p.is_dir() { Ask::Folder(Some(p)) } else if p.exists() { Ask::Pick(p) } else { Ask::Folder(Some(p)) }
}

pub fn main() -> i32 {
    let (mut dir, mut only, mut root, mut turn, mut ask) = (None, None, default::CLASSES.to_string(), None, None); let mut args = std::env::args().skip(1).peekable();
    while let Some(a) = args.next() { if let Some(d) = a.strip_prefix("--data-dir=") { dir = Some(d.to_string()) } else if let Some(d) = a.strip_prefix("--only-in=") { only = Some(PathBuf::from(d)) } else if let Some(r) = a.strip_prefix("--classes=") { root = r.into() } else if a == "--make-default" { turn = Some(true) } else if a == "--undo-default" { turn = Some(false) } else if a == "--select" { if let Some(p) = args.next() { ask = Some(p) } } else if !a.starts_with("--") { ask = Some(a) } }
    if let Err(e) = paths::init(dir.as_deref()) { unsafe { MessageBoxW(None, &HSTRING::from(format!("Starzline Files couldn't use its folder: {e}")), w!("Starzline Files"), MB_OK | MB_ICONERROR); } return 1 } if let Some(p) = &only { ops::only_in(p.clone()) }
    std::panic::set_hook(Box::new(|i| log(format!("Unhandled: {i}"))));
    if let Some(on) = turn { exec::init(); settings::load(only.is_none()); let r = if on { default::turn_on(&root) } else { default::turn_off(&root) }; if let Err(e) = &r { log(format!("What opens folders: {e}")) } return r.is_err() as i32 }
    let ask = meaning(&ask.unwrap_or_default()); if let Ask::Other(s) = &ask { return forward(s) }
    let class = channel(); unsafe {
        let _m = CreateMutexW(None, true, &HSTRING::from(format!("Local\\{class}"))); if GetLastError() == ERROR_ALREADY_EXISTS && hand_over(&class, &ask) { return 0 }
        let _ = SetCurrentProcessExplicitAppUserModelID(w!("Starzline.Files")); if let Err(e) = OleInitialize(None) { log(format!("Windows components: {e}")) }
    }
    exec::init(); settings::load(only.is_none()); theme::init(); events::listen(|e| for w in windows() { w.hear(e) }); listen(&class); places::look(); show(ask, true); run(); settings::flush(); clip::keep(); 0
}
fn channel() -> String { let s = paths::data().to_string_lossy().to_lowercase(); let n = s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)); format!("StarzlineFiles-{n:016x}") }

fn run() { unsafe { let mut m = MSG::default(); while GetMessageW(&mut m, None, 0, 0).0 > 0 { if (m.message == WM_KEYDOWN || m.message == WM_SYSKEYDOWN) && exec::guard(|| key(m.hwnd, m.wParam.0 as u16)).unwrap_or(false) { continue } let _ = TranslateMessage(&m); DispatchMessageW(&m); } } }
fn key(h: HWND, k: u16) -> bool { if popup::key(k) { return true } let root = unsafe { GetAncestor(h, GA_ROOTOWNER) }; windows().iter().find(|w| w.hwnd() == root).is_some_and(|w| w.key(k)) }

pub fn open_window(p: Place) -> Option<Rc<Window>> { let Some(w) = Window::create() else { log("A window couldn't be made"); return None }; WINDOWS.with(|l| l.borrow_mut().push(w.clone())); w.open_tab(p, true); Some(w) }
/// `fresh` is for starting up. Later requests go into a new tab of the window used last.
fn show(a: Ask, fresh: bool) {
    let (place, pick) = match a { Ask::Folder(None) => (Place::Home, None), Ask::Folder(Some(p)) => (Place::Folder(p), None), Ask::Pick(p) => (p.parent().map_or(Place::Home, |d| Place::Folder(d.into())), Some(p)), Ask::Other(_) => return };
    let w = match windows().last() { Some(w) if !fresh => { let there = w.active().filter(|t| t.place() == place); if there.is_none() { w.open_tab(place, true); } w.come_forward(); Some(w.clone()) } _ => open_window(place) }; if let (Some(w), Some(p)) = (w, pick) && let Some(t) = w.active() { t.pick_when_there(vec![p]); t.load(&w, true) }
}
pub fn closed(w: &Rc<Window>) { WINDOWS.with(|l| l.borrow_mut().retain(|x| !Rc::ptr_eq(x, w))); if windows().is_empty() { unsafe { PostQuitMessage(0) } } }
/// With every window minimised there's no reason to hold on to memory.
pub fn resting() { if windows().iter().all(|w| w.minimized()) { crate::icons::forget(); let _ = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) }; } }
pub fn set_icons(h: HWND) { unsafe { let me = GetModuleHandleW(None).unwrap_or_default(); for (which, size) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] { let n = windows::Win32::UI::HiDpi::GetSystemMetricsForDpi(size, windows::Win32::UI::HiDpi::GetDpiForWindow(h)); if let Ok(i) = LoadImageW(Some(me.into()), PCWSTR(1 as *const u16), IMAGE_ICON, n, n, LR_SHARED) { SendMessageW(h, WM_SETICON, Some(WPARAM(which as usize)), Some(LPARAM(i.0 as isize))); } } } }

/// File Explorer may hand the same thing straight back to whatever opens folders, which is us. Twice in about a second means it did.
fn forward(s: &str) -> i32 {
    let f = paths::file("passed-on"); let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64); let last = std::fs::read_to_string(&f).unwrap_or_default(); if let Some((t, what)) = last.split_once('\n') && what == s && t.parse::<u64>().is_ok_and(|t| now.saturating_sub(t) < 1200) { log(format!("File Explorer gave this back: {s}")); return 1 }
    let _ = unsafe { OleInitialize(None) }; let _ = std::fs::write(&f, format!("{now}\n{s}")); !shell::explorer(s) as i32
}

// ---------- one running copy ----------

const HELLO: usize = 0x5346_494C;
fn hand_over(class: &str, a: &Ask) -> bool { unsafe {
    let s = match a { Ask::Folder(Some(p)) | Ask::Pick(p) => p.to_string_lossy().into_owned(), _ => String::new() }; let v: Vec<u16> = s.encode_utf16().collect(); let d = COPYDATASTRUCT { dwData: HELLO, cbData: (v.len() * 2) as u32, lpData: v.as_ptr() as *mut _ };
    for _ in 0..40 { if let Ok(h) = FindWindowExW(Some(HWND_MESSAGE), None, &HSTRING::from(class), None) { let mut pid = 0; GetWindowThreadProcessId(h, Some(&mut pid)); let _ = AllowSetForegroundWindow(pid); let mut r = 0; if SendMessageTimeoutW(h, WM_COPYDATA, WPARAM(0), LPARAM(&raw const d as isize), SMTO_ABORTIFHUNG, 5000, Some(&mut r)).0 != 0 && r == 1 { return true } } std::thread::sleep(std::time::Duration::from_millis(100)) } false
} }
fn listen(class: &str) { unsafe { let c = HSTRING::from(class); RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(hear), lpszClassName: PCWSTR(c.as_ptr()), ..Default::default() }); let _ = CreateWindowExW(Default::default(), &c, w!(""), Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None); } }
/// Any program can send this, so all it can do is show a folder.
extern "system" fn hear(h: HWND, m: u32, wp: WPARAM, l: LPARAM) -> LRESULT { unsafe {
    if m != WM_COPYDATA { return DefWindowProcW(h, m, wp, l) } let d = &*(l.0 as *const COPYDATASTRUCT); if d.dwData != HELLO || d.cbData > 65536 { return LRESULT(0) } let s = if d.cbData < 2 || d.lpData.is_null() { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(d.lpData as *const u16, d.cbData as usize / 2)) }; exec::post(move || show(meaning(&s), false)); LRESULT(1)
} }

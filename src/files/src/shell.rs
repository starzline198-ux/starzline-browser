//! Asking Windows to open things, and showing Windows' own right-click menu.
use crate::core::paths::log;
use crate::{clip, exec, ops};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Interface, PCSTR, PCWSTR, w};

fn run(h: HWND, what: &str, args: Option<&str>, dir: Option<&Path>) -> bool {
    if ops::testing() { log(format!("open {what} {}", args.unwrap_or(""))); return true } let (args, dir) = (args.map(HSTRING::from), dir.map(|d| HSTRING::from(d.as_os_str()))); let p = |s: &Option<HSTRING>| s.as_ref().map_or(PCWSTR::null(), |s| PCWSTR(s.as_ptr()));
    let r = unsafe { ShellExecuteW(Some(h), PCWSTR::null(), &HSTRING::from(what), p(&args), p(&dir), SW_SHOWNORMAL) }.0 as isize; if r <= 32 && r != 5 { log(format!("Windows couldn't open something (code {r})")) } r > 32 || r == 5 // 5 is the person saying no to Windows' question
}
/// Opens a file with whatever program it belongs to. Programs run through here too, so Windows can warn first.
/// A name with no ending could be completed to that of a program beside it, so for those Windows asks which program to use.
pub fn open(h: HWND, p: &Path) -> bool { if p.extension().is_none() && p.is_file() { open_with(h, p); return true } if ops::testing() { return run(h, &p.to_string_lossy(), None, None) } run(h, &p.to_string_lossy(), None, p.parent()) }
/// Shows a place in File Explorer. Its "open in new window" action always means File Explorer, so this works even when folders normally open here; starting explorer.exe would come straight back.
pub fn explorer(what: &str) -> bool {
    if ops::testing() { log(format!("explorer {what}")); return true } let f = HSTRING::from(what); let mut i = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI, lpVerb: w!("opennewwindow"), lpFile: PCWSTR(f.as_ptr()), nShow: SW_SHOWNORMAL.0, ..Default::default() };
    unsafe { let _ = AllowSetForegroundWindow(ASFW_ANY); ShellExecuteExW(&mut i) }.inspect_err(|e| log(format!("File Explorer: {e}"))).is_ok()
}
/// Both by their full address: by name alone, one planted in the folder being looked at could start instead.
pub fn terminal(h: HWND, p: &Path) {
    let from = |v: &str, rest: &str| std::env::var(v).ok().map(|d| Path::new(&d).join(rest)).filter(|p| p.symlink_metadata().is_ok()); let wt = from("LOCALAPPDATA", r"Microsoft\WindowsApps\wt.exe"); if let Some(e) = wt && run(h, &e.to_string_lossy(), Some("-d ."), Some(p)) { return }
    if let Some(e) = from("SystemRoot", r"System32\WindowsPowerShell\v1.0\powershell.exe") { run(h, &e.to_string_lossy(), None, Some(p)); }
}
pub fn open_with(h: HWND, p: &Path) { if ops::testing() { return log(format!("open with {}", p.display())) } let f = HSTRING::from(p.as_os_str()); let _ = unsafe { SHOpenWithDialog(Some(h), &OPENASINFO { pcszFile: PCWSTR(f.as_ptr()), pcszClass: PCWSTR::null(), oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_EXEC }) }; }
pub fn properties(h: HWND, l: &[PathBuf]) { if ops::testing() { return log(format!("properties {l:?}")) } unsafe { if let [p] = l { let _ = SHObjectProperties(Some(h), SHOP_FILEPATH, &HSTRING::from(p.as_os_str()), PCWSTR::null()); } else if let Ok(d) = clip::data(l) { let _ = SHMultiFileProperties(&d, 0); } } }
/// Where a shortcut leads, if it leads to a folder. Never searches for a lost one or asks anything.
pub fn shortcut(p: &Path) -> Option<PathBuf> { unsafe {
    let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?; l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(p.as_os_str()), STGM_READ).ok()?; let mut b = [0u16; 1024]; l.GetPath(&mut b, std::ptr::null_mut(), 0).ok()?; let n = b.iter().position(|c| *c == 0)?; let t = PathBuf::from(String::from_utf16_lossy(&b[..n])); t.is_dir().then_some(t)
} }

// ---------- Windows' own menu, with whatever other programs have added to it ----------

thread_local! { static MENU: RefCell<Option<IContextMenu2>> = const { RefCell::new(None) }; }
/// Some entries draw themselves, and need to be told when.
pub fn menu_message(m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if !matches!(m, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) { return None } let c = MENU.with(|x| x.borrow().clone())?; unsafe {
        if let Ok(three) = c.cast::<IContextMenu3>() { let mut r = LRESULT(0); three.HandleMenuMsg2(m, w, l, Some(&mut r)).ok()?; return Some(r) } c.HandleMenuMsg(m, w, l).ok()?; Some(LRESULT(if m == WM_INITMENUPOPUP { 0 } else { 1 }))
    }
}
/// Everything Windows offers for these files. `after` runs once something was chosen.
pub fn windows_menu(h: HWND, l: &[PathBuf], after: impl FnOnce() + 'static) {
    if ops::testing() { return log("windows menu") } let mut at = POINT::default(); let _ = unsafe { GetCursorPos(&mut at) };
    let go = || -> windows::core::Result<bool> { unsafe {
        let c: IContextMenu = clip::array(l)?.BindToHandler(None, &BHID_SFUIObject)?; let menu = CreatePopupMenu()?; c.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL | CMF_EXPLORE).ok()?; MENU.with(|x| *x.borrow_mut() = c.cast().ok());
        let _ = SetForegroundWindow(h); let n = TrackPopupMenuEx(menu, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, at.x, at.y, h, None).0; MENU.with(|x| *x.borrow_mut() = None);
        let r = if n > 0 { let i = CMINVOKECOMMANDINFOEX { cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32, fMask: 0x4000 | 0x2000_0000, hwnd: h, lpVerb: PCSTR((n - 1) as usize as *const u8), lpVerbW: PCWSTR((n - 1) as usize as *const u16), nShow: SW_SHOWNORMAL.0, ptInvoke: at, ..Default::default() }; c.InvokeCommand((&raw const i).cast()).map(|_| true) } else { Ok(false) }; let _ = DestroyMenu(menu); r
    } };
    match go() { Ok(true) => { exec::after(400, after); } Ok(false) => {} Err(e) => log(format!("Windows' menu: {e}")) }
}

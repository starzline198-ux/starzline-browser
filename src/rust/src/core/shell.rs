//! Asking Windows to open things.
use super::{downloads, paths::log};
use std::path::Path;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

fn run(what: &str, args: Option<&str>) {
    let args = args.map(HSTRING::from);
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(what), args.as_ref().map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr())), None, SW_SHOWNORMAL) };
    if r.0 as isize <= 32 { log(format!("Windows couldn't open something (code {})", r.0 as isize)) }
}
/// Opening a program runs it, so this goes through the normal route where Windows can warn first.
pub fn open_file(path: &str) { run(path, None) }
pub fn open_uri(uri: &str) { run(uri, None) }
pub fn show_in_folder(path: &str) {
    let p = Path::new(path);
    if p.exists() { return run("explorer.exe", Some(&format!("/select,\"{path}\""))) }
    let dir = p.parent().filter(|d| d.is_dir()).map(Path::to_path_buf).unwrap_or_else(downloads::folder);
    run("explorer.exe", Some(&format!("\"{}\"", dir.display())));
}
/// Lets the person drag a file out of Starzline, as from a folder. Returns when they let go. The file can be copied or linked, never moved.
pub fn drag_file(h: windows::Win32::Foundation::HWND, path: &str) -> bool { unsafe {
    use windows::Win32::System::{Com::IDataObject, Ole::{DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE}}; let Ok(data) = file_data(path) else { return false }; let data: IDataObject = data;
    match windows::Win32::UI::Shell::SHDoDragDrop(Some(h), &data, None, DROPEFFECT_COPY | DROPEFFECT_LINK) { Ok(e) => e != DROPEFFECT_NONE, Err(e) => { log(format!("Dragging a file: {e}")); false } }
} }
fn file_data(path: &str) -> windows::core::Result<windows::Win32::System::Com::IDataObject> { unsafe { use windows::Win32::UI::Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName}; let i: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?; i.BindToHandler(None, &BHID_DataObject) } }
/// "Done", then "5 minutes ago" and so on, for lists of finished things.
pub fn ago(time: i64) -> String { let m = (super::now() - time).max(0) / 60_000; let say = |n: i64, what: &str| format!("{n} {what}{} ago", if n == 1 { "" } else { "s" }); if m < 1 { "Done".into() } else if m < 60 { say(m, "minute") } else if m < 1440 { say(m / 60, "hour") } else { say(m / 1440, "day") } }
pub fn size(b: f64) -> String {
    const K: f64 = 1024.0; const M: f64 = K * K; const G: f64 = M * K;
    if b >= G { format!("{:.1} GB", b / G) } else if b >= 100.0 * M { format!("{:.0} MB", b / M) } else if b >= M { format!("{:.1} MB", b / M) } else if b >= K { format!("{:.0} KB", b / K) } else { format!("{} bytes", b as i64) }
}

/// Unpacks a .zip with the copy of tar that comes with Windows, which refuses names that lead outside the folder.
pub fn unzip(zip: &std::path::Path, to: &std::path::Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt; const NO_WINDOW: u32 = 0x0800_0000;
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()); let done = std::process::Command::new(format!(r"{root}\System32\tar.exe")).arg("-xf").arg(zip).arg("-C").arg(to).creation_flags(NO_WINDOW).output().map_err(super::say)?;
    if done.status.success() { Ok(()) } else { Err("That file couldn't be unpacked. It may be damaged.".into()) }
}

#[cfg(test)]
mod drag_tests {
    /// Other programs ask for the file in this form when it's dropped on them.
    #[test] fn a_dragged_file_is_offered_as_a_file() { unsafe {
        use windows::Win32::System::{Com::{DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL}, Ole::{CF_HDROP, OleInitialize}}; let _ = OleInitialize(None); let f = std::env::temp_dir().join(format!("starzline-drag-{}.txt", std::process::id())); std::fs::write(&f, "x").unwrap();
        let d = super::file_data(&f.to_string_lossy()).unwrap(); let ask = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }; assert!(d.QueryGetData(&ask).is_ok()); drop(d); let _ = std::fs::remove_file(&f); assert!(super::file_data(r"C:\no\such\file.txt").is_err());
    } }
}

/// Windows' own encryption, tied to this person's account. `close` locks, otherwise it opens. `salt` keeps one kind of secret from being opened as another.
pub fn seal(data: &[u8], salt: &[u8], close: bool) -> super::Res<Vec<u8>> { unsafe {
    use windows::Win32::Foundation::{HLOCAL, LocalFree}; use windows::Win32::Security::Cryptography::*;
    let blob = |b: &[u8]| CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 }; let mut out = CRYPT_INTEGER_BLOB::default(); let (d, s) = (blob(data), blob(salt));
    if close { CryptProtectData(&d, PCWSTR::null(), Some(&s), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) } else { CryptUnprotectData(&d, None, Some(&s), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }.map_err(|e| e.message())?;
    let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec(); let _ = LocalFree(Some(HLOCAL(out.pbData.cast()))); Ok(v)
} }

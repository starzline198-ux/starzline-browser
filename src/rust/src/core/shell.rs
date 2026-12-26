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

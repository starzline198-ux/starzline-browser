//! Every file Starzline writes lives under one folder, so uninstalling or moving a profile is simple.
use std::cell::RefCell;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

static DATA: RwLock<Option<PathBuf>> = RwLock::new(None);
thread_local! { static OWN: RefCell<Option<PathBuf>> = const { RefCell::new(None) }; }

pub fn init(over: Option<&str>) -> std::io::Result<()> {
    let p = match over.filter(|s| !s.trim().is_empty()) {
        Some(d) => std::path::absolute(d)?,
        None => local_app_data().join("Starzline"),
    };
    std::fs::create_dir_all(p.join("Favicons"))?;
    OWN.with(|o| *o.borrow_mut() = Some(p.clone()));
    *DATA.write().unwrap() = Some(p);
    Ok(())
}
/// The profile folder. A thread that set its own (each test does) keeps using that one.
pub fn data() -> PathBuf { OWN.with(|o| o.borrow().clone()).or_else(|| DATA.read().unwrap().clone()).unwrap_or_default() }
pub fn file(name: &str) -> PathBuf { data().join(name) }
pub fn engine() -> PathBuf { file("Engine") }
pub fn favicons() -> PathBuf { file("Favicons") }
/// The folder the program itself is in.
pub fn program() -> PathBuf { std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default() }
pub fn local_app_data() -> PathBuf { std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default() }
pub fn roaming_app_data() -> PathBuf { std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default() }
pub fn home() -> PathBuf { std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default() }

/// For finding out what start-up spends its time on: with STARZLINE_TIMES set, writes down how long after the program began this was reached.
pub fn mark(what: &str) {
    thread_local! { static ON: bool = std::env::var_os("STARZLINE_TIMES").is_some(); } if !ON.with(|o| *o) { return }
    use windows::Win32::{Foundation::FILETIME, System::{SystemInformation::GetSystemTimePreciseAsFileTime, Threading::{GetCurrentProcess, GetProcessTimes}}}; let mut t = [FILETIME::default(); 4]; let [a, b, c, d] = &mut t; let n = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    let gone = unsafe { let _ = GetProcessTimes(GetCurrentProcess(), a, b, c, d); n(GetSystemTimePreciseAsFileTime()).saturating_sub(n(*a)) / 10_000 }; log(format!("time {gone} ms: {what}"))
}
pub fn log(line: impl AsRef<str>) {
    // logging must never take the browser down
    let f = file("starzline.log");
    if std::fs::metadata(&f).is_ok_and(|m| m.len() > 512 * 1024) { let _ = std::fs::remove_file(&f); }
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
        let _ = writeln!(o, "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, line.as_ref());
    }
}

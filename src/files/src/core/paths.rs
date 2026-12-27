//! Where Starzline Files keeps its own settings, and nothing else.
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;

static DATA: OnceLock<PathBuf> = OnceLock::new();
pub fn init(over: Option<&str>) -> std::io::Result<()> {
    let p = match over { Some(d) => std::path::absolute(d)?, None => std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default().join("Starzline Files") };
    std::fs::create_dir_all(&p)?; let _ = DATA.set(p); Ok(())
}
pub fn data() -> PathBuf { DATA.get().cloned().unwrap_or_else(std::env::temp_dir) }
pub fn file(name: &str) -> PathBuf { data().join(name) }
/// Logging must never take the program down.
pub fn log(line: impl AsRef<str>) {
    let f = file("files.log"); if std::fs::metadata(&f).is_ok_and(|m| m.len() > 256 * 1024) { let _ = std::fs::remove_file(&f); } let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    if let Ok(mut o) = std::fs::OpenOptions::new().create(true).append(true).open(f) { let _ = writeln!(o, "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, line.as_ref()); }
}

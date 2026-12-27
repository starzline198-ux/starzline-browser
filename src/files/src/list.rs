//! What's in a folder, and in what order. Only ever looks.
use std::cmp::Ordering;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Globalization::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::UI::Shell::StrCmpLogicalW;
use windows::core::PCWSTR;

#[derive(Clone, Debug)]
pub struct Entry { pub name: String, pub path: PathBuf, pub dir: bool, pub size: u64, /** When it was last changed, the way Windows counts. */ pub time: u64, pub attrs: u32, /** The name for sorting. */ key: Box<[u16]> }

impl Entry {
    fn new(path: PathBuf, m: &std::fs::Metadata) -> Self {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string_lossy().into_owned()); let key = name.encode_utf16().chain(Some(0)).collect(); let attrs = m.file_attributes();
        Self { name, dir: attrs & FILE_ATTRIBUTE_DIRECTORY.0 != 0, size: m.file_size(), time: m.last_write_time(), attrs, path, key }
    }
    pub fn hidden(&self) -> bool { self.attrs & FILE_ATTRIBUTE_HIDDEN.0 != 0 }
    /// A link to somewhere else. Searching doesn't follow these, or it could go round for ever.
    pub fn link(&self) -> bool { self.attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 }
    /// Kept online by OneDrive or the like. Reading what's inside would download it, so nothing here does.
    pub fn online(&self) -> bool { self.attrs & (FILE_ATTRIBUTE_OFFLINE.0 | FILE_ATTRIBUTE_RECALL_ON_OPEN.0 | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0) != 0 }
    pub fn ending(&self) -> String { if self.dir { String::new() } else { self.path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() } }
    /// The name as shown, with or without the ending.
    pub fn shown(&self, endings: bool) -> &str { if endings || self.dir { &self.name } else { match self.name.rfind('.') { Some(i) if i > 0 => &self.name[..i], _ => &self.name } } }
}

/// Reads a folder. Everything comes from the folder itself, so no file in it is opened.
pub fn read(dir: &Path) -> Result<Vec<Entry>, String> {
    let l = std::fs::read_dir(dir).map_err(|e| why(&e))?; Ok(l.flatten().filter_map(|d| d.metadata().ok().map(|m| Entry::new(d.path(), &m))).collect())
}
pub fn why(e: &std::io::Error) -> String {
    match (e.kind(), e.raw_os_error()) {
        (std::io::ErrorKind::NotFound, _) => "This folder isn't here. It may have been moved, renamed or deleted.".into(), (std::io::ErrorKind::PermissionDenied, _) => "Windows doesn't let your account open this folder.".into(),
        (_, Some(21)) => "There's nothing in this drive.".into(), (_, Some(53 | 67 | 64 | 1231)) => "That computer or shared folder can't be reached.".into(), (_, Some(267)) => "That isn't a folder.".into(), _ => format!("This folder couldn't be opened. Windows says: {e}"),
    }
}

/// "2" before "10", and the same order as Windows.
fn by_name(a: &Entry, b: &Entry) -> Ordering { unsafe { StrCmpLogicalW(PCWSTR(a.key.as_ptr()), PCWSTR(b.key.as_ptr())) }.cmp(&0).then_with(|| a.key.cmp(&b.key)) }
/// Places in `l`, in the order to show them. Folders always come first.
pub fn order(l: &[Entry], sort: &str, down: bool, hidden: bool) -> Vec<u32> {
    let mut v: Vec<u32> = (0..l.len() as u32).filter(|i| hidden || !l[*i as usize].hidden()).collect(); let kinds: Vec<String> = if sort == "kind" { l.iter().map(Entry::ending).collect() } else { vec![] };
    v.sort_by(|a, b| { let (x, y) = (&l[*a as usize], &l[*b as usize]); let o = match sort { "time" => x.time.cmp(&y.time), "size" => x.size.cmp(&y.size), "kind" => kinds[*a as usize].cmp(&kinds[*b as usize]), _ => Ordering::Equal }.then_with(|| by_name(x, y)); y.dir.cmp(&x.dir).then(if down { o.reverse() } else { o }) }); v
}

/// "Today 14:05", or the date the way this PC writes it.
pub fn when(t: u64) -> String { unsafe {
    if t == 0 { return String::new() } let f = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 }; let (mut u, mut s) = (SYSTEMTIME::default(), SYSTEMTIME::default()); if FileTimeToSystemTime(&f, &mut u).is_err() || SystemTimeToTzSpecificLocalTime(None, &u, &mut s).is_err() { return String::new() }
    let now = windows::Win32::System::SystemInformation::GetLocalTime(); let mut b = [0u16; 80]; let text = |b: &[u16], n: i32| String::from_utf16_lossy(&b[..(n - 1).max(0) as usize]); let n = GetTimeFormatEx(PCWSTR::null(), TIME_NOSECONDS, Some(&s), PCWSTR::null(), Some(&mut b)); let clock = text(&b, n);
    if (now.wYear, now.wMonth, now.wDay) == (s.wYear, s.wMonth, s.wDay) { return format!("Today {clock}") } let n = GetDateFormatEx(PCWSTR::null(), DATE_SHORTDATE, Some(&s), PCWSTR::null(), Some(&mut b), PCWSTR::null()); format!("{} {clock}", text(&b, n))
} }

/// Tidies an address: no `\\?\` in front, `C:` means `C:\`, and no stray slash or quote at the end.
pub fn tidy(s: &str) -> PathBuf {
    let s = s.trim().trim_matches('"'); let s = s.strip_prefix(r"\\?\UNC\").map(|r| format!(r"\\{r}")).unwrap_or_else(|| s.strip_prefix(r"\\?\").unwrap_or(s).to_string()).replace('/', r"\"); if s.len() == 2 && s.ends_with(':') { return PathBuf::from(s + r"\") }
    let p = std::path::absolute(&s).unwrap_or_else(|_| s.clone().into()); let t = p.to_string_lossy(); if t.len() > 3 && t.ends_with('\\') && !p.parent().is_none() { PathBuf::from(t.trim_end_matches('\\')) } else { p }
}
/// Whether two names are the same place as far as Windows is concerned.
pub fn same(a: &Path, b: &Path) -> bool { let k = |p: &Path| p.as_os_str().encode_wide().map(|c| if c == b'/' as u16 { b'\\' as u16 } else if c < 128 { (c as u8).to_ascii_lowercase() as u16 } else { c }).collect::<Vec<_>>(); let t = |p: &Path| p.to_string_lossy().to_lowercase().replace('/', "\\"); k(a) == k(b) || t(a) == t(b) }
/// Whether `p` is `root` or something in it.
pub fn inside(p: &Path, root: &Path) -> bool { p.ancestors().any(|a| same(a, root)) }

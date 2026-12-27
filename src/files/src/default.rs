//! Making folders open here instead of in File Explorer, and putting that back. Only this person's own settings are touched, never the PC's.
//!
//! Windows looks under Folder\shell\open for what opens a folder. A person's own entry comes before the PC's, so adding one is
//! enough, and taking it away again leaves everything as it was.
use crate::core::paths::log;
use std::path::PathBuf;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows::core::{HSTRING, PCWSTR, w};

pub const CLASSES: &str = r"Software\Classes";
/// The key whose `command` says what runs, and whether it's given the folder.
const VERBS: &[(&str, bool)] = &[(r"Folder\shell\open", true), (r"Folder\shell\explore", true), (r"CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow", false)]; // the last is Win+E
const EXE: &str = "starzlinefiles.exe";

fn me() -> PathBuf { std::env::current_exe().unwrap_or_default() }
fn read(key: &str) -> Option<String> { unsafe { let mut b = [0u16; 2048]; let mut n = size_of_val(&b) as u32; (RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(key), PCWSTR::null(), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND, None, Some(b.as_mut_ptr().cast()), Some(&mut n)) == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)])) } }
fn write(key: &str, command: &str) -> Result<(), String> { unsafe {
    let mut k = HKEY::default(); let bytes = |s: &str| s.encode_utf16().chain(Some(0)).flat_map(u16::to_le_bytes).collect::<Vec<u8>>(); let r = RegCreateKeyExW(HKEY_CURRENT_USER, &HSTRING::from(key), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, None, &mut k, None); if r != ERROR_SUCCESS { return Err(windows::core::Error::from(r.to_hresult()).message()) }
    // File Explorer's own entry names a component to use instead of a command. An empty one here means "no, run the command".
    let mut r = RegSetValueExW(k, PCWSTR::null(), None, REG_SZ, Some(&bytes(command))); if r == ERROR_SUCCESS { r = RegSetValueExW(k, w!("DelegateExecute"), None, REG_SZ, Some(&bytes(""))) } let _ = RegCloseKey(k); if r == ERROR_SUCCESS { Ok(()) } else { Err(windows::core::Error::from(r.to_hresult()).message()) }
} }
fn exists(key: &str) -> bool { unsafe { let mut k = HKEY::default(); let r = RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(key), None, KEY_READ, &mut k); if r == ERROR_SUCCESS { let _ = RegCloseKey(k); } r == ERROR_SUCCESS } }
/// Removes a key only if there's nothing in it.
fn drop_empty(key: &str) { unsafe { let mut k = HKEY::default(); if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(key), None, KEY_READ, &mut k) != ERROR_SUCCESS { return } let (mut keys, mut values) = (1, 1); let r = RegQueryInfoKeyW(k, None, None, None, Some(&mut keys), None, None, Some(&mut values), None, None, None, None); let _ = RegCloseKey(k); if r == ERROR_SUCCESS && keys == 0 && values == 0 { let _ = RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(key)); } } }
fn tell() { unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) } }

pub fn is_on(root: &str) -> bool { read(&format!(r"{root}\{}\command", VERBS[0].0)).is_some_and(|c| c.to_lowercase().contains(EXE)) }
/// Whether another program has already put itself in charge of any of these.
fn taken(root: &str) -> bool { VERBS.iter().any(|(k, _)| { let key = format!(r"{root}\{k}"); exists(&key) && !read(&format!(r"{key}\command")).is_some_and(|c| c.to_lowercase().contains(EXE)) }) }
pub fn turn_on(root: &str) -> Result<(), String> {
    let exe = me(); let low = exe.to_string_lossy().to_lowercase(); if root == CLASSES && (!low.ends_with(EXE) || low.contains(r"\temp\") || low.contains(r"\target\")) { return Err("This copy isn't installed in a lasting place, so folders could stop opening if it was moved.".into()) } if taken(root) { return Err("Another program already opens folders. Turn that off there first.".into()) }
    for (k, takes) in VERBS { if let Err(e) = write(&format!(r"{root}\{k}\command"), &if *takes { format!("\"{}\" \"%1\"", exe.display()) } else { format!("\"{}\"", exe.display()) }) { log(format!("Setting what opens folders: {e}")); let _ = turn_off(root); return Err(e) } } tell(); Ok(())
}
pub fn turn_off(root: &str) -> Result<(), String> {
    let mut wrong = None; for (k, _) in VERBS {
        let key = format!(r"{root}\{k}"); if !read(&format!(r"{key}\command")).is_some_and(|c| c.to_lowercase().contains(EXE)) { continue } // someone else's by now, so it's left alone
        let r = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&key)) }; if r != ERROR_SUCCESS { wrong = Some(windows::core::Error::from(r.to_hresult()).message()); continue } let mut up = key.as_str(); while let Some(i) = up.rfind('\\') { up = &up[..i]; if up == root { break } drop_empty(up) }
    } tell(); wrong.map_or(Ok(()), Err)
}

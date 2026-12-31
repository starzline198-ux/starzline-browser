//! Data and rules. Nothing in here draws anything.
pub mod accounts;
pub mod bookmarks;
pub mod commands;
pub mod downloads;
pub mod favicons;
pub mod fileicon;
pub mod groups;
pub mod history;
pub mod jsonfile;
pub mod omnibox;
pub mod passwords;
pub mod paths;
pub mod session;
pub mod settings;
pub mod shell;
pub mod sqlite;
pub mod suggest;
pub mod unlock;
pub mod zoom;

/// What went wrong, in words a person can read.
pub type Res<T> = Result<T, String>;
pub fn say<E: std::fmt::Display>(e: E) -> String { e.to_string() }

pub fn new_id() -> String {
    let g = unsafe { windows::Win32::System::Com::CoCreateGuid() }.unwrap_or_default();
    format!("{:032x}", g.to_u128())
}
/// Unix milliseconds.
pub fn now() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }
pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }
pub fn has(hay: &str, needle: &str) -> bool { hay.to_lowercase().contains(&needle.to_lowercase()) }

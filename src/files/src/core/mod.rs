//! Small helpers and preferences. The shared drawing code looks for some of these by name.
#[allow(dead_code)]
#[path = "../../../rust/src/core/jsonfile.rs"]
pub mod jsonfile;
pub mod paths;
pub mod settings;

pub mod favicons { pub struct Picture { pub w: u32, pub h: u32, pub bgra: Vec<u8> } }
/// Starzline Browser draws people's pictures with the same code. There are none here.
pub mod accounts {
    use super::favicons::Picture;
    pub struct Account;
    pub fn picture(_: &Account) -> Option<std::rc::Rc<Picture>> { None }
    pub fn letter(_: &Account) -> String { String::new() }
}
pub mod commands { use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VIRTUAL_KEY}; pub fn down(k: VIRTUAL_KEY) -> bool { unsafe { GetKeyState(k.0 as i32) < 0 } } }

pub fn say<E: std::fmt::Display>(e: E) -> String { e.to_string() }
pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }

pub fn size(b: u64) -> String {
    let b = b as f64; const K: f64 = 1024.0; const M: f64 = K * K; const G: f64 = M * K; const T: f64 = G * K;
    if b >= T { format!("{:.2} TB", b / T) } else if b >= G { format!("{:.1} GB", b / G) } else if b >= 100.0 * M { format!("{:.0} MB", b / M) } else if b >= M { format!("{:.1} MB", b / M) } else if b >= K { format!("{:.0} KB", b / K) } else if b == 1.0 { "1 byte".into() } else { format!("{b} bytes") }
}
/// 12,345 rather than 12345.
pub fn number(n: usize) -> String { let s = n.to_string(); let mut o = String::new(); for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { o.push(',') } o.push(c) } o }
pub fn items(n: usize) -> String { if n == 1 { "1 item".into() } else { format!("{} items", number(n)) } }

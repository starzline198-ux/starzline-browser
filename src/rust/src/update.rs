//! Updates. Each release has a small signed note saying which version it is and what its setup file must look like.
//! The key that signs it never leaves the maker's PC and its other half is built in here, so whoever controls the download page still can't pass off a file of their own.
use crate::core::{Res, paths::{self, log}, say, settings};
use crate::engine::tab::Prompt;
use crate::events::{Event, fire};
use crate::{app, exec, http};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::{fs::OpenOptionsExt, process::CommandExt};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use windows::Win32::Security::Cryptography::*;

const HOME: &str = "https://github.com/starzline198-ux/starzline-browser/releases/";
/// The public half of the signing key: two numbers of 32 bytes.
static KEY: &[u8; 64] = include_bytes!("../update-key.pub");
const DAY: u32 = 24 * 60 * 60 * 1000;
const LARGEST: u64 = 300 << 20;
const READ_ONLY: u32 = 1; // others may read the file while it's checked and run, and nothing may change it

#[derive(Clone, Debug, PartialEq)]
pub struct Release { pub version: String, size: u64, sha256: String }
/// A setup file that passed every check, held open so that it stays the one that was checked.
struct Checked { path: PathBuf, _held: File }
thread_local! {
    static NOTICE: RefCell<Option<Rc<Prompt>>> = const { RefCell::new(None) }; static FOUND: RefCell<Option<Release>> = const { RefCell::new(None) }; static LATER: RefCell<String> = const { RefCell::new(String::new()) };
    static WORKING: Cell<bool> = const { Cell::new(false) }; static READY: RefCell<Option<Checked>> = const { RefCell::new(None) };
}

fn number(v: &str) -> Option<[u16; 3]> { let p: Vec<_> = v.split('.').collect(); if p.len() != 3 || !v.bytes().all(|b| b.is_ascii_digit() || b == b'.') { return None } Some([p[0].parse().ok()?, p[1].parse().ok()?, p[2].parse().ok()?]) }
fn newer(v: &str, than: &str) -> bool { matches!((number(v), number(than)), (Some(a), Some(b)) if a > b) }
pub fn unhex(s: &str) -> Option<Vec<u8>> { if s.len() % 2 != 0 || !s.bytes().all(|b| b.is_ascii_hexdigit()) { return None } (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect() }
pub fn sha256(b: &[u8]) -> Res<[u8; 32]> { let mut h = [0; 32]; unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, b, &mut h) }.ok().map_err(say)?; Ok(h) }
/// ECDSA on the P-256 curve, done by Windows.
fn signed(text: &[u8], signature: &[u8], key: &[u8; 64]) -> bool {
    let Ok(h) = sha256(text) else { return false }; if signature.len() != 64 { return false } let mut blob = Vec::with_capacity(72); blob.extend(0x3153_4345u32.to_le_bytes()); blob.extend(32u32.to_le_bytes()); blob.extend(std::hint::black_box(key));
    unsafe { let mut k = BCRYPT_KEY_HANDLE::default(); if BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, None, BCRYPT_ECCPUBLIC_BLOB, &mut k, &blob, 0).is_err() { return false } let r = BCryptVerifySignature(k, None, &h, signature, BCRYPT_FLAGS(0)).is_ok(); let _ = BCryptDestroyKey(k); r }
}
/// Reads the note that comes with a release. Nothing in it is looked at before its signature has been checked.
fn read(note: &[u8], key: &[u8; 64]) -> Res<Release> {
    let bad = || "The answer wasn't signed by Starzline's maker, so it was ignored.".to_string(); let n: Value = serde_json::from_slice(note).map_err(|_| bad())?; let (text, sign) = (n["release"].as_str().ok_or_else(bad)?, n["signature"].as_str().and_then(unhex).ok_or_else(bad)?); if !signed(text.as_bytes(), &sign, key) { return Err(bad()) }
    let r: Value = serde_json::from_str(text).map_err(|_| bad())?; let (v, size, sha) = (r["version"].as_str().unwrap_or(""), r["size"].as_u64().unwrap_or(0), r["sha256"].as_str().unwrap_or("").to_lowercase());
    if r["app"] != "Starzline Browser" || number(v).is_none() || !(1..=LARGEST).contains(&size) || unhex(&sha).is_none_or(|h| h.len() != 32) { return Err(bad()) } Ok(Release { version: v.into(), size, sha256: sha })
}

/// Only a copy put here by the setup file can be replaced by one.
fn installed() -> bool { paths::program().join("unins000.exe").is_file() }
/// Where releases are. A test profile never asks GitHub; it can only be pointed at this PC.
fn home() -> Option<String> {
    if let Some(t) = std::env::var("STARZLINE_UPDATES").ok().filter(|t| t.starts_with("http://127.0.0.1:")) { return Some(t) } (paths::data() == paths::local_app_data().join("Starzline")).then(|| HOME.to_string())
}

pub fn notice() -> Option<Rc<Prompt>> { NOTICE.with(|n| n.borrow().clone()) }
fn show(text: String, buttons: Vec<(&'static str, Rc<dyn Fn()>, bool)>) { NOTICE.with(|n| *n.borrow_mut() = Some(Rc::new(Prompt { icon: "download", text, stays: true, buttons, dismissed: None }))); fire(Event::Update) }
fn hide() { NOTICE.with(|n| n.take()); fire(Event::Update) }
/// Closed with the X: this version isn't mentioned again until Starzline is next opened.
pub fn dismiss(p: &Rc<Prompt>) { if !notice().is_some_and(|n| Rc::ptr_eq(&n, p)) { return } if let Some(r) = FOUND.with(|f| f.borrow().clone()) { LATER.with(|l| *l.borrow_mut() = r.version) } hide() }
fn offer(r: &Release) {
    let page = format!("{HOME}tag/v{}", r.version); let news = move || if let Some(w) = app::windows().into_iter().rev().find(|w| !w.private) { w.open_tab(Some(&page), true, None); };
    show(format!("Starzline {} is ready. Updating takes a few seconds and brings your tabs back.", r.version), vec![("Update", Rc::new(|| exec::spawn(update())), true), ("What's new", Rc::new(news), false)])
}

/// Looks now, a little after starting, and then once a day.
pub fn start() { exec::spawn(async { let old = paths::file("Updates"); exec::sleep(if home().is_some_and(|h| h != HOME) { 300 } else { 15_000 }).await; exec::background(move || { let _ = std::fs::remove_dir_all(old); }).await; loop { if installed() && settings::cur().update_check && let Err(e) = look().await { log(format!("Updates: {e}")) } exec::sleep(DAY).await } }) }
async fn look() -> Res<Option<Release>> {
    let Some(at) = home() else { return Ok(None) }; if WORKING.get() { return Ok(FOUND.with(|f| f.borrow().clone())) } let note = exec::background(move || http::get(&format!("{at}latest/download/latest.json"), 15_000)).await.unwrap_or_else(|| Err("It stopped unexpectedly.".into()))?;
    let r = read(&note, KEY)?; if !newer(&r.version, app::VERSION) { return Ok(None) } FOUND.with(|f| *f.borrow_mut() = Some(r.clone())); if !WORKING.get() && LATER.with(|l| *l.borrow() != r.version) { offer(&r) } Ok(Some(r))
}
/// "Check for updates" in Settings.
pub async fn check() -> String {
    if !installed() { return "This copy wasn't installed with the setup file, so it can't update itself.".into() } LATER.with(|l| l.borrow_mut().clear());
    match look().await { Ok(Some(r)) => format!("Starzline {} is ready. Choose Update at the top of the window.", r.version), Ok(None) => format!("You have the newest version, {}.", app::VERSION), Err(e) => format!("Couldn't check. {e}") }
}

/// Fetches the setup file into a folder of its own and checks it.
fn fetch(r: &Release, at: &str, dir: &Path, progress: impl Fn(u64)) -> Res<Checked> {
    std::fs::create_dir_all(dir).map_err(say)?; let path = dir.join(format!("Starzline-Setup-{}.exe", r.version)); let url = format!("{at}download/v{0}/Starzline-Setup-{0}.exe", r.version);
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).share_mode(0).open(&path).map_err(say)?; let (mut got, mut bad) = (0u64, None);
    let code = http::send(&http::Request { method: "GET", url: &url, headers: &[], body: &[], timeout: 30_000 }, |b| { got += b.len() as u64; if got > r.size { return false } if let Err(e) = f.write_all(b) { bad = Some(say(e)); return false } progress(got * 100 / r.size); true })?;
    if !(200..300).contains(&code) { return Err(format!("The server answered {code}.")) } if let Some(e) = bad { return Err(e) } if got != r.size { return Err("The download wasn't complete.".into()) } f.sync_all().map_err(say)?; drop(f);
    // checked through the same handle that keeps it from being changed
    let mut held = std::fs::OpenOptions::new().read(true).share_mode(READ_ONLY).open(&path).map_err(say)?; let mut all = Vec::with_capacity(r.size as usize); held.read_to_end(&mut all).map_err(say)?;
    if all.len() as u64 != r.size || sha256(&all)?[..] != unhex(&r.sha256).unwrap_or_default()[..] { return Err("The file isn't the one Starzline's maker signed, so it wasn't used.".into()) } Ok(Checked { path, _held: held })
}
async fn update() {
    let (Some(r), Some(at)) = (FOUND.with(|f| f.borrow().clone()), home()) else { return }; if WORKING.replace(true) { return } show(format!("Getting Starzline {}…", r.version), vec![]);
    let got = if READY.with(|x| x.borrow().is_some()) { Ok(()) } else {
        let (r2, dir) = (r.clone(), paths::file("Updates").join(crate::core::new_id())); let last = std::sync::atomic::AtomicU64::new(0);
        let tell = { let v = r.version.clone(); move |n: u64| if n / 5 != last.swap(n, std::sync::atomic::Ordering::Relaxed) / 5 { let v = v.clone(); exec::send(move || if WORKING.get() { show(format!("Getting Starzline {v}… {n}%"), vec![]) }) } };
        exec::background(move || fetch(&r2, &at, &dir, tell)).await.unwrap_or_else(|| Err("It stopped unexpectedly.".into())).map(|c| READY.with(|x| *x.borrow_mut() = Some(c)))
    };
    if let Err(e) = got { log(format!("Update: {e}")); WORKING.set(false); return show(format!("The update didn't work. {e}"), vec![("Try again", Rc::new(|| exec::spawn(update())), true)]) }
    show(format!("Starzline {} is about to be installed.", r.version), vec![]); if !app::may_restart().await { WORKING.set(false); return offer(&r) } app::quit()
}
/// The last thing Starzline does: hands over to the setup file, which waits for it to be gone, replaces it and opens it again.
pub fn finish() {
    let Some(c) = READY.with(|r| r.take()).filter(|_| WORKING.get()) else { return }; let Ok(me) = std::env::current_exe() else { return }; let mut run = std::process::Command::new(&c.path); run.args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]).arg(format!("/back={}", me.display())); if paths::data() != paths::local_app_data().join("Starzline") { run.arg(format!("/profile={}", paths::data().display())); }
    if let Err(e) = run.current_dir(paths::program()).creation_flags(0x0800_0000).spawn() { log(format!("Update: {e}")); let mut again = std::process::Command::new(me); again.arg("--update-failed"); if paths::data() != paths::local_app_data().join("Starzline") { again.arg(format!("--data-dir={}", paths::data().display())); } let _ = again.spawn(); }
}
/// After setup has opened Starzline again.
pub fn finished(worked: bool) {
    if worked { if let Some(w) = app::windows().last() { w.toast(&format!("Starzline is up to date. This is {}.", app::VERSION)) } } else { show(format!("The update couldn't be installed. This is still Starzline {}.", app::VERSION), vec![("Get it from the website", Rc::new(|| if let Some(w) = app::windows().last() { w.open_tab(Some(&format!("{HOME}latest")), true, None); }), true)]) }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Made with a throwaway key by Node, the way tools/sign-update.mjs does it.
    const NOTE: &str = include_str!("../tests/update-note.json"); const TEST_KEY: &[u8; 64] = include_bytes!("../tests/update-key.pub");
    #[test] fn only_a_signed_note_counts() {
        let r = read(NOTE.as_bytes(), TEST_KEY).unwrap(); assert_eq!((r.version.as_str(), r.size), ("1.2.3", 5)); assert!(read(NOTE.as_bytes(), KEY).is_err(), "another key's signature");
        for (a, b) in [("1.2.3", "9.2.3"), ("\"signature\":\"", "\"signature\":\"00"), ("size", "sise"), ("Browser", "Browsre")] { let n = NOTE.replacen(a, b, 1); assert_ne!(n, NOTE); assert!(read(n.as_bytes(), TEST_KEY).is_err(), "{a}") }
        for n in ["", "{}", "[]", "null", "{\"release\":1,\"signature\":2}", "{\"release\":\"{}\",\"signature\":\"\"}"] { assert!(read(n.as_bytes(), TEST_KEY).is_err(), "{n}") }
        let mut other = *TEST_KEY; other[5] ^= 1; assert!(read(NOTE.as_bytes(), &other).is_err());
    }
    #[test] fn only_forwards() {
        for (a, b) in [("1.0.1", "1.0.0"), ("1.0.10", "1.0.9"), ("1.1.0", "1.0.99"), ("2.0.0", "1.9.9")] { assert!(newer(a, b)); assert!(!newer(b, a)) } assert!(!newer("1.0.0", "1.0.0"));
        for v in ["", "1.0", "1.0.0.1", "1.0.x", "1.0.-1", "1.0.+2", "1..2", "9.0.0/../../evil", "1.0.70000", " 2.0.0"] { assert!(!newer(v, "1.0.0"), "{v}") }
    }
}

//! The Google accounts signed in to in this browser, for the button in the toolbar.
//! All it holds is what Google's own pages show in their top right corner: a name, an address and a picture. No passwords, no cookies.
use super::{favicons::{self, Picture}, jsonfile::JsonFile, paths};
use crate::events::{Event, fire};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use url::Url;

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Account { pub email: String, pub name: String, pub picture: String, pub from: String }

thread_local! {
    static FILE: Cell<Option<&'static JsonFile<Vec<Account>>>> = const { Cell::new(None) };
    static ROUND: RefCell<HashMap<String, Option<Rc<Picture>>>> = RefCell::default();
}
fn file() -> &'static JsonFile<Vec<Account>> { FILE.get().expect("accounts are loaded first") }
pub fn load() { FILE.set(Some(JsonFile::open(paths::file("accounts.json"), 800))); }
pub fn flush() { file().flush() }
/// The one used last comes first.
pub fn all() -> Vec<Account> { file().get().clone() }

/// Pages of Google's own that carry the account button. Places where other people can put up pages, like Sites and Docs, aren't here.
pub fn shows_account(url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| u.scheme() == "https" && ["www.google.com", "mail.google.com", "myaccount.google.com", "drive.google.com", "calendar.google.com"].contains(&u.host_str().unwrap_or("")))
}
/// Finds the account button, or says that the page offers to sign in instead.
pub const LOOK: &str = r#"(() => {
  for (const a of document.querySelectorAll('a[href^="https://accounts.google.com/"][aria-label]')) {
    const t = a.getAttribute("aria-label"), m = t.match(/([^\s()<>:@]+@[^\s()<>:@]+\.[^\s()<>:@]+)\)?\s*$/);
    if (m) return { email: m[1], name: t.slice(0, m.index).replace(/^[^:]*:/, "").replace(/[\s(]+$/, "").trim(), picture: a.querySelector("img")?.src ?? "" };
  }
  return { out: !!document.querySelector('a[href^="https://accounts.google.com/ServiceLogin"]') };
})()"#;

/// Asks Google for everyone signed in here, the way the account menu on its own pages does. The button alone only ever names the account in use.
pub const EVERYONE: &str = r#"(async () => {
  const r = await fetch("https://accounts.google.com/ListAccounts?gpsia=1&source=ogb&json=standard", { method: "POST", credentials: "include" }); if (!r.ok) return [];
  const l = JSON.parse(await r.text())?.[1]; if (!Array.isArray(l)) return []; const s = v => typeof v === "string" ? v : "";
  return l.filter(a => Array.isArray(a) && s(a[3]).includes("@") && a[9] !== 0 && a[14] !== 1).slice(0, 12).map(a => ({ email: s(a[3]), name: s(a[2]), picture: s(a[4]).replace(/^\/\//, "https://") }));
})()"#;

/// Where to fetch the picture at a size that stays sharp. Only from where Google keeps them.
pub fn picture_url(u: &str) -> Option<String> {
    let p = Url::parse(u).ok()?; if p.scheme() != "https" || !p.host_str()?.ends_with(".googleusercontent.com") { return None }
    Some(match u.rfind("=s") { Some(i) => format!("{}=s96-c", &u[..i]), None => u.into() })
}
pub fn has_picture(email: &str, from: &str) -> bool { file().get().iter().any(|a| a.email == email && a.from == from && !a.picture.is_empty()) }

/// Adds accounts that are signed in but haven't been used here yet, after the ones that have.
pub fn also(l: Vec<(String, String, Option<(Vec<u8>, String)>)>) {
    let front = all(); for (email, name, pic) in l.into_iter().rev() { let known = all().iter().any(|a| a.email == email); if !known || pic.is_some() { seen(&email, &name, pic) } }
    let mut now = all(); let place = |a: &Account| front.iter().position(|f| f.email == a.email).unwrap_or(usize::MAX); now.sort_by_key(place); if *file().get() != now { *file().edit() = now; changed() }
}
/// Notes that this account is in use. `picture` is the file and where it came from, if there's a new one.
pub fn seen(email: &str, name: &str, picture: Option<(Vec<u8>, String)>) {
    let ok = |s: &str| s.chars().count() <= 254 && !s.chars().any(char::is_control); if !ok(email) || !email.contains('@') { return }
    let mut l = all(); let mut a = l.iter().position(|a| a.email == email).map(|i| l.remove(i)).unwrap_or_default(); a.email = email.into(); if !name.is_empty() && ok(name) { a.name = name.into() }
    if let Some((bytes, from)) = picture && bytes.len() < 200_000 && favicons::decode(&bytes, 64).is_some() { a.picture = favicons::base64(&bytes); a.from = from }
    l.insert(0, a); l.truncate(12); if *file().get() == l { return }
    *file().edit() = l; changed()
}
pub fn clear() { if file().get().is_empty() { return } file().edit().clear(); changed(); file().flush(); let _ = std::fs::remove_file(paths::file("accounts.json.bak")); }
fn changed() { ROUND.with(|r| r.borrow_mut().clear()); file().changed(); fire(Event::Setting("accounts".into())) }

/// The picture cut to a circle.
pub fn picture(a: &Account) -> Option<Rc<Picture>> {
    if let Some(p) = ROUND.with(|r| r.borrow().get(&a.email).cloned()) { return p }
    let p = favicons::unbase64(a.picture.as_bytes()).and_then(|b| favicons::decode(&b, 64)).map(|mut p| { round(&mut p); Rc::new(p) }); ROUND.with(|r| r.borrow_mut().insert(a.email.clone(), p.clone())); p
}
fn round(p: &mut Picture) {
    let (w, h) = (p.w as f32, p.h as f32); let r = w.min(h) / 2.0;
    for (i, px) in p.bgra.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i as u32 % p.w) as f32 + 0.5 - w / 2.0, (i as u32 / p.w) as f32 + 0.5 - h / 2.0); let k = (r - x.hypot(y) + 0.5).clamp(0.0, 1.0);
        for v in px { *v = (*v as f32 * k).round() as u8 }
    }
}
/// The letter shown when there's no picture.
pub fn letter(a: &Account) -> String { a.name.chars().chain(a.email.chars()).find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default() }

/// A Google page opened as this account.
pub fn address(page: &str, email: &str) -> String { Url::parse_with_params(page, [("authuser", email)]).map(String::from).unwrap_or_else(|_| page.into()) }

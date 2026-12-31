//! Extensions from other browsers, from a folder or from a downloaded file. We keep our own copy of each one,
//! so the browser it came from isn't touched and can be uninstalled. The engine runs them.
use super::com::{text, yes};
use super::shield;
use crate::events::{Event, fire};
use crate::core::{Res, favicons, paths, say, shell};
use serde_json::{Map, Value, json};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use webview2_com::Microsoft::Web::WebView2::Win32::*;

/// Parts of Chrome itself that happen to be extensions. They only work there.
const CHROMES_OWN: &[&str] = &["ghbmnnjooekpmoecnnnilnnbdlolhkhi", "nmmhkkegccagdldgiimedpiccmgmieda", "ahfgeienlihckogmohjhadlkjgocpleb", "mhjfbmdgcfjbbpaeojofohoefgiehjai"];
const LARGEST: u64 = 300 << 20;

/// An extension that could be added.
#[derive(Clone)]
pub struct Found { pub id: String, pub name: String, pub version: String, pub dir: PathBuf, pub was_on: bool, manifest: Value, /** Which one on our shelf it is, and the release it came from. */ pub shelf: Option<(String, String)> }

fn read_json(p: &Path) -> Option<Value> { let b = std::fs::read(p).ok()?; serde_json::from_slice(b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b)).ok() }
pub fn is_id(s: &str) -> bool { s.len() == 32 && s.bytes().all(|b| (b'a'..=b'p').contains(&b)) }
/// "1.10.2_0" is newer than "1.9".
fn version_key(s: &str) -> Vec<u32> { s.split(['.', '_']).map(|n| n.parse().unwrap_or(0)).collect() }

impl Found {
    /// Reads an unpacked extension. Themes and old Chrome apps aren't extensions.
    pub fn read(dir: &Path, id: &str) -> Res<Self> {
        let m = read_json(&dir.join("manifest.json")).filter(Value::is_object).ok_or("That folder has no manifest.json in it, so it isn't an extension")?;
        if m.get("theme").is_some() { return Err("That's a theme, not an extension. Colours are in Settings.".into()) } if m.get("app").is_some() { return Err("That's an old Chrome app, which browsers no longer run".into()) }
        let words = m["default_locale"].as_str().filter(|l| l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')).and_then(|l| read_json(&dir.join("_locales").join(l).join("messages.json"))).unwrap_or_default();
        let raw = m["name"].as_str().unwrap_or(""); let name = match raw.strip_prefix("__MSG_").and_then(|k| k.strip_suffix("__")) { Some(k) => words.as_object().and_then(|w| w.iter().find(|x| x.0.eq_ignore_ascii_case(k))).and_then(|x| x.1["message"].as_str()).unwrap_or("").to_string(), None => raw.to_string() };
        let name: String = name.chars().filter(|c| !c.is_control()).take(80).collect(); if name.trim().is_empty() { return Err("That extension has no name, so it can't be shown safely".into()) }
        Ok(Self { id: id.into(), name: name.trim().into(), version: m["version"].as_str().unwrap_or("").chars().take(30).collect(), dir: dir.into(), was_on: true, manifest: m, shelf: None })
    }
    /// Chromium stopped running the older kind, so WebView2 can't either.
    pub fn too_old(&self) -> bool { self.manifest["manifest_version"].as_i64().unwrap_or(0) < 3 }
    fn hosts(&self) -> Vec<&str> {
        let m = &self.manifest; let scripts = m["content_scripts"].as_array().into_iter().flatten().flat_map(|s| s["matches"].as_array().into_iter().flatten());
        m["host_permissions"].as_array().into_iter().flatten().chain(scripts).chain(m["permissions"].as_array().into_iter().flatten()).filter_map(Value::as_str).filter(|s| s.contains("://") || *s == "<all_urls>").collect()
    }
    /// What it will be able to do, in plain words, most serious first.
    pub fn access(&self) -> Vec<String> {
        let mut out = vec![]; let hosts = self.hosts(); let everywhere = |h: &&str| *h == "<all_urls>" || h.split_once("://").is_some_and(|x| { let s = x.1.split('/').next().unwrap_or("").trim_start_matches("*."); s == "*" || !s.is_empty() && !s.contains('.') && !s.starts_with("localhost") }); // "*.com" is as good as everywhere
        if hosts.iter().any(everywhere) { out.push("Read and change everything on every website you visit".to_string()) }
        else if !hosts.is_empty() { let mut l: Vec<_> = hosts.iter().filter_map(|h| h.split_once("://")).map(|x| x.1.split('/').next().unwrap_or("").trim_start_matches("*.").to_string()).filter(|h| !h.is_empty()).collect(); l.sort(); l.dedup(); let more = l.len().saturating_sub(4); l.truncate(4); out.push(format!("Read and change what's on {}{}", l.join(", "), if more > 0 { format!(" and {more} more") } else { String::new() })) }
        let has: Vec<_> = self.manifest["permissions"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        for (p, t) in [("debugger", "Take full control of pages"), ("nativeMessaging", "Talk to other programs on this PC"), ("cookies", "Read sign-in cookies for the sites above"), ("history", "Read your browsing history"), ("tabs", "See the addresses of your open tabs"), ("bookmarks", "Read and change your bookmarks"), ("downloads", "Manage your downloads"), ("clipboardRead", "Read what you copy"), ("management", "Manage your other extensions"), ("proxy", "Change how you connect to the internet"), ("privacy", "Change privacy settings"), ("geolocation", "Know where you are")] { if has.contains(&p) { out.push(t.into()) } }
        if ["optional_permissions", "optional_host_permissions"].iter().any(|k| self.manifest[*k].as_array().is_some_and(|l| !l.is_empty())) { out.push("Ask for more than this later".into()) }
        out
    }
    /// Password managers and wallets are never ticked for you, because a copy that stops being updated is a bigger risk there.
    pub fn careful(&self) -> bool { let n = self.name.to_lowercase(); ["password", "wallet", "authenticator", "vault", "2fa", "metamask", "bitwarden", "lastpass", "dashlane", "keeper", "keepass", "nordpass", "roboform", "phantom", "coinbase", "1pass", "crypto", "ledger", "rabby"].iter().any(|w| n.contains(w)) }
    fn icon(&self) -> Option<PathBuf> {
        let i = self.manifest["icons"].as_object()?; let mut l: Vec<(u32, &str)> = i.iter().filter_map(|(k, v)| Some((k.parse().ok()?, v.as_str()?))).collect(); l.sort_by_key(|x| if x.0 >= 48 { (0, x.0) } else { (1, u32::MAX - x.0) });
        l.first().and_then(|x| inside(&self.dir, x.1))
    }
    pub fn json(&self) -> Value { json!({"id": self.id, "name": self.name, "version": self.version, "access": self.access(), "careful": self.careful(), "old": self.too_old(), "wasOn": self.was_on, "icon": self.icon().and_then(|p| picture(&p))}) }
}
/// A file the extension names, only if it's really inside its folder.
fn inside(dir: &Path, name: &str) -> Option<PathBuf> { let name = name.split(['?', '#']).next()?.trim_start_matches(['/', '\\']); if name.is_empty() || name.contains(':') || name.split(['/', '\\']).any(|p| p == "..") { return None } let p = dir.join(name); p.is_file().then_some(p) }
fn picture(p: &Path) -> Option<String> { let b = std::fs::read(p).ok().filter(|b| b.len() < 1 << 20)?; let kind = match p.extension()?.to_str()?.to_ascii_lowercase().as_str() { "png" => "png", "svg" => "svg+xml", "jpg" | "jpeg" => "jpeg", "webp" => "webp", "gif" => "gif", _ => return None }; Some(format!("data:image/{kind};base64,{}", favicons::base64(&b))) }

/// What's installed in another Chromium browser's profile, by name. Nothing there is changed.
pub fn find(profile: &Path) -> Vec<Found> {
    let prefs: Vec<Value> = ["Secure Preferences", "Preferences"].iter().filter_map(|f| read_json(&profile.join(f))).map(|p| p["extensions"]["settings"].clone()).collect(); let mut out = vec![];
    for d in std::fs::read_dir(profile.join("Extensions")).into_iter().flatten().flatten() {
        let id = d.file_name().to_string_lossy().into_owned(); if !is_id(&id) || CHROMES_OWN.contains(&&*id) { continue }
        let mut versions: Vec<PathBuf> = std::fs::read_dir(d.path()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.join("manifest.json").is_file()).collect(); versions.sort_by_key(|p| version_key(&p.file_name().unwrap_or_default().to_string_lossy()));
        let Some(mut f) = versions.last().and_then(|p| Found::read(p, &id).ok()) else { continue };
        if let Some(s) = prefs.iter().find_map(|p| p.get(&id)) { f.was_on = s["state"].as_i64() != Some(0) && s.get("disable_reasons").is_none_or(|r| r.as_i64().unwrap_or(0) == 0 && r.as_array().is_none_or(Vec::is_empty)) } out.push(f);
    }
    out.sort_by_key(|f| f.name.to_lowercase()); out
}

fn home() -> PathBuf { paths::file("Extensions") }
fn aside(to: &Path) -> PathBuf { to.with_extension("old") }
/// Copies an extension into our own folder. The engine refuses names that start with "_" at the top, which are the other browser's own notes.
fn copy(f: &Found, to: &Path) -> Res<()> {
    fn walk(from: &Path, to: &Path, top: bool, left: &mut u64) -> Res<()> {
        std::fs::create_dir_all(to).map_err(say)?;
        for e in std::fs::read_dir(from).map_err(say)? {
            let e = e.map_err(say)?; let n = e.file_name(); let kind = e.file_type().map_err(say)?; if kind.is_symlink() || top && n.to_string_lossy().starts_with('_') && n != "_locales" { continue }
            if kind.is_dir() { walk(&e.path(), &to.join(&n), false, left)?; continue } let size = e.metadata().map_err(say)?.len(); *left = left.checked_sub(size).ok_or("It's too big")?; std::fs::copy(e.path(), to.join(&n)).map_err(say)?;
        } Ok(())
    }
    let part = to.with_extension("new"); let _ = std::fs::remove_dir_all(&part); let mut left = LARGEST;
    if let Err(e) = walk(&f.dir, &part, true, &mut left) { let _ = std::fs::remove_dir_all(&part); return Err(e) }
    // the one that's there is put aside whole, so if anything goes wrong it can come back as it was
    let old = aside(to); let _ = std::fs::remove_dir_all(&old); if to.exists() && let Err(e) = std::fs::rename(to, &old) { let _ = std::fs::remove_dir_all(&part); return Err(say(e)) }
    std::fs::rename(&part, to).map_err(|e| { let _ = std::fs::rename(&old, to); say(e) })
}

// ---------- what we know about the ones that are installed ----------

fn notes() -> Map<String, Value> { read_json(&paths::file("extensions.json")).and_then(|v| v.as_object().cloned()).unwrap_or_default() }
fn save_notes(m: Map<String, Value>) -> Res<()> { std::fs::write(paths::file("extensions.json"), Value::Object(m).to_string()).map_err(say) }
fn note<'a>(m: &'a Map<String, Value>, id: &str, k: &str) -> &'a str { match m.get(id) { Some(Value::String(s)) if k == "popup" => s, Some(v) => v[k].as_str().unwrap_or(""), None => "" } }
/// The address of an extension's pop-up or settings page, if it has one.
pub fn page(id: &str, which: &str) -> Option<String> { let m = notes(); let p = note(&m, id, which); (is_id(id) && !p.is_empty()).then(|| format!("chrome-extension://{id}/{}", p.trim_start_matches('/'))) }

/// What the toolbar shows about each one.
#[derive(Clone)]
pub struct Item { pub id: String, pub name: String, pub on: bool, pub popup: bool, pub options: bool, pub pinned: bool, pub icon: Option<Rc<favicons::Picture>> }
thread_local! { static ITEMS: RefCell<Vec<Item>> = const { RefCell::new(vec![]) }; }
pub fn installed() -> Vec<Item> { ITEMS.with(|i| i.borrow().clone()) }
/// Asks the engine what's there and tells the toolbar.
pub async fn refresh(p: &ICoreWebView2Profile) {
    let m = notes(); let Ok(l) = shield::extensions(p).await else { return };
    let l = l.iter().map(|x| (text(|t| unsafe { x.Id(t) }), text(|t| unsafe { x.Name(t) }), yes(|b| unsafe { x.IsEnabled(b) }))).filter(|x| m.contains_key(&x.0) || x.1 != shield::NAME && !x.1.starts_with("Microsoft")).map(|(id, name, on)| {
        let f = Found::read(Path::new(note(&m, &id, "dir")), &id).ok(); let icon = f.as_ref().and_then(Found::icon).and_then(|p| std::fs::read(p).ok()).and_then(|b| favicons::decode(&b, 48)).map(Rc::new);
        Item { name: f.map_or(name, |f| f.name), on, popup: !note(&m, &id, "popup").is_empty(), options: !note(&m, &id, "options").is_empty(), pinned: m.get(&id).is_some_and(|v| v["pin"] == true), icon, id }
    }).collect(); ITEMS.set(l); fire(Event::Setting("extensions".into()))
}
/// The release each one from the shelf was added from.
pub fn from_shelf() -> std::collections::HashMap<String, String> { notes().values().filter_map(|v| Some((v["shelf"].as_str().filter(|s| !s.is_empty())?.to_string(), v["tag"].as_str().unwrap_or("").to_string()))).collect() }
pub fn pin(id: &str, on: bool) { let mut m = notes(); if let Some(v) = m.get_mut(id) && v.is_object() { v["pin"] = on.into(); let _ = save_notes(m); } ITEMS.with(|i| for x in i.borrow_mut().iter_mut().filter(|x| x.id == id) { x.pinned = on }) }

/// Adds a copy of an extension. Slow parts run on another thread.
pub async fn add(p: &ICoreWebView2Profile, f: Found) -> Res<()> {
    if f.too_old() { return Err("It's an older kind of extension that Chromium browsers no longer run".into()) }
    // the same folder each time, because that decides its number in the engine, and so which saved data is its own
    let key = if let Some((k, _)) = &f.shelf { format!("shelf-{k}") } else if is_id(&f.id) { f.id.clone() } else { crate::core::new_id() }; let dir = home().join(&key); let (f1, to) = (f.clone(), dir.clone());
    crate::exec::background(move || { std::fs::create_dir_all(home()).map_err(say)?; copy(&f1, &to) }).await.ok_or("It couldn't be copied")??;
    let old = aside(&dir); let x = match shield::add(p, &dir.to_string_lossy()).await { Ok(Some(x)) => x, no => {
        let _ = std::fs::remove_dir_all(&dir); if old.exists() && std::fs::rename(&old, &dir).is_ok() { let _ = shield::add(p, &dir.to_string_lossy()).await; refresh(p).await } return Err(match no { Err(e) => format!("The engine didn't accept it: {}", e.message()), _ => "The engine didn't accept it".into() })
    } }; let _ = std::fs::remove_dir_all(&old);
    let m = &f.manifest; let action = if m["action"].is_object() { &m["action"] } else { &m["browser_action"] }; let options = m["options_ui"]["page"].as_str().or_else(|| m["options_page"].as_str()).unwrap_or("");
    let mut all = notes(); let id = text(|t| unsafe { x.Id(t) }); let pin = all.get(&id).is_some_and(|v| v["pin"] == true); let (shelf, tag) = f.shelf.clone().unwrap_or_default(); all.insert(id, json!({"pin": pin, "shelf": shelf, "tag": tag, "popup": action["default_popup"].as_str().unwrap_or(""), "options": options, "dir": dir.to_string_lossy(), "version": f.version, "name": f.name})); save_notes(all)?; refresh(p).await; Ok(())
}
pub async fn list(p: &ICoreWebView2Profile) -> Res<Value> {
    let m = notes(); let l = shield::extensions(p).await.map_err(|e| e.message())?.into_iter().map(|x| (text(|t| unsafe { x.Id(t) }), text(|t| unsafe { x.Name(t) }), yes(|b| unsafe { x.IsEnabled(b) }))).filter(|x| m.contains_key(&x.0) || x.1 != shield::NAME && !x.1.starts_with("Microsoft"));
    Ok(l.map(|(id, name, on)| { let f = Some(note(&m, &id, "dir")).filter(|d| !d.is_empty()).and_then(|d| Found::read(Path::new(d), &id).ok()); json!({"name": f.as_ref().map_or(name, |f| f.name.clone()), "on": on, "popup": !note(&m, &id, "popup").is_empty(), "options": !note(&m, &id, "options").is_empty(), "version": note(&m, &id, "version"), "access": f.as_ref().map(Found::access).unwrap_or_default(), "icon": f.as_ref().and_then(Found::icon).and_then(|p| picture(&p)), "id": id}) }).collect())
}
/// Removes an extension, its data, and our copy of it. A folder someone added before we kept copies is left alone.
pub async fn remove(p: &ICoreWebView2Profile, id: &str) -> Res<()> {
    for x in shield::extensions(p).await.map_err(|e| e.message())? { if text(|t| unsafe { x.Id(t) }) == id { shield::remove(&x).await.map_err(|e| e.message())? } }
    let mut m = notes(); let dir = PathBuf::from(note(&m, id, "dir")); if dir.parent() == Some(home().as_path()) { let _ = std::fs::remove_dir_all(&dir); } m.shift_remove(id); save_notes(m)?; refresh(p).await; Ok(())
}

// ---------- a downloaded file ----------

/// Unpacks a .zip or .crx into a temporary folder and reads it.
pub fn open_file(file: &Path) -> Res<Found> {
    let b = std::fs::read(file).map_err(say)?; if b.len() as u64 > LARGEST { return Err("That file is too big to be an extension".into()) }
    let zip = if b.starts_with(b"Cr24") { let n = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as usize); match (n(4), n(8)) { (Some(3), Some(h)) => b.get(12 + h..).ok_or("That file is damaged")?, _ => return Err("That file is damaged or too old".into()) } } else { &b[..] };
    if !zip.starts_with(b"PK") { return Err("That isn't an extension file. It should end in .zip or .crx.".into()) }
    let dir = unpacked(); let _ = std::fs::remove_dir_all(&dir); std::fs::create_dir_all(dir.join("x")).map_err(say)?; let z = dir.join("x.zip"); std::fs::write(&z, zip).map_err(say)?;
    shell::unzip(&z, &dir.join("x"))?; let mut at = dir.join("x"); // some downloads have everything inside one more folder
    if !at.join("manifest.json").is_file() { let l: Vec<_> = std::fs::read_dir(&at).map_err(say)?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect(); if let [one] = &l[..] { at = one.clone() } }
    Found::read(&at, "")
}
fn unpacked() -> PathBuf { paths::file("Extensions").join("unpacking") }
pub fn tidy() { let _ = std::fs::remove_dir_all(unpacked()); }

#[cfg(test)]
mod tests {
    use super::*;
    fn made(name: &str, files: &[(&str, &str)]) -> PathBuf { let d = std::env::temp_dir().join(format!("starzline-ext-{}", crate::core::new_id())).join(name); for (f, t) in files { let p = d.join(f); std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, t).unwrap() } d }
    const ID: &str = "abcdefghijklmnopabcdefghijklmnop";

    #[test] fn finds_what_another_browser_has() {
        let old = format!("Extensions/{ID}/1.9_0/manifest.json"); let new = format!("Extensions/{ID}/1.10_0/manifest.json"); let words = format!("Extensions/{ID}/1.10_0/_locales/en/messages.json"); let theme = "Extensions/ppppppppppppppppppppppppppppppoo/1_0/manifest.json"; let prefs = json!({"extensions": {"settings": {ID: {"state": 0}}}}).to_string();
        let p = made("Default", &[(&old, r#"{"name":"Old","version":"1.9","manifest_version":2}"#), (&new, r#"{"name":"__MSG_appName__","version":"1.10","manifest_version":3,"default_locale":"en","permissions":["tabs","storage"],"host_permissions":["*://*/*"]}"#), (&words, r#"{"appname":{"message":"Night Pages"}}"#), (theme, r#"{"name":"Blue","version":"1","manifest_version":3,"theme":{}}"#), ("Extensions/Temp/x", ""), ("Secure Preferences", &prefs)]);
        let l = find(&p); assert_eq!(l.len(), 1); let f = &l[0]; assert_eq!((f.name.as_str(), f.version.as_str(), f.too_old(), f.was_on, f.careful()), ("Night Pages", "1.10", false, false, false)); assert_eq!(f.access(), ["Read and change everything on every website you visit", "See the addresses of your open tabs"]);
        std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
    }
    #[test] fn copies_leave_out_the_other_browsers_notes_and_stay_inside() {
        let p = made("x", &[("manifest.json", r#"{"name":"Safe Wallet","version":"1","manifest_version":3,"icons":{"16":"i.png","128":"../../secret.png"},"content_scripts":[{"matches":["https://*.example.com/*"]}]}"#), ("i.png", "i"), ("_metadata/verified.json", "{}"), ("_locales/en/messages.json", "{}"), ("js/_a.js", "1")]);
        let f = Found::read(&p, ID).unwrap(); assert!(f.careful()); assert_eq!(f.access(), ["Read and change what's on example.com"]); assert!(f.icon().is_none()); assert_eq!(inside(&p, "/i.png"), Some(p.join("i.png"))); assert_eq!(inside(&p, "js/../../y"), None); assert_eq!(inside(&p, "C:/Windows/win.ini"), None);
        let to = p.parent().unwrap().join("copy"); copy(&f, &to).unwrap(); copy(&f, &to).unwrap(); assert!(to.join("js/_a.js").is_file() && to.join("_locales/en/messages.json").is_file() && !to.join("_metadata").exists()); std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
    }
    #[test] fn not_everything_is_an_extension() { let p = made("x", &[("readme.txt", "")]); assert!(Found::read(&p, "").is_err()); std::fs::remove_dir_all(p.parent().unwrap()).unwrap(); assert!(!is_id("abc") && !is_id("zbcdefghijklmnopabcdefghijklmnop") && is_id(ID)); }
}

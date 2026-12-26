//! Brings bookmarks, history, the download list and favourite sites from other browsers.
//! Saved passwords and sign-ins are deliberately not touched: browsers lock them to themselves,
//! and getting round that lock is what password-stealing malware does.
use crate::core::{Res, bookmarks::{self, Bookmark}, downloads, history::{self, Entry}, new_id, omnibox, paths, say, settings::{self, Shortcut}, sqlite::Sqlite};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Serialize)]
pub struct Source { pub id: String, pub browser: String, pub profile: String, #[serde(skip)] pub dir: PathBuf, #[serde(skip)] pub firefox: bool }
#[derive(Default, Debug, Serialize)]
pub struct Outcome { pub bookmarks: i32, pub history: i32, pub downloads: i32, pub shortcuts: i32, pub problems: Vec<String> }
#[derive(Clone, Copy)]
pub struct Want { pub bookmarks: bool, pub history: bool, pub downloads: bool, pub shortcuts: bool }

fn folders(p: &Path) -> Vec<PathBuf> { let mut v: Vec<_> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect(); v.sort(); v }
fn leaf(p: &Path) -> String { p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() }

pub fn find() -> Vec<Source> { find_in(&paths::local_app_data(), &paths::roaming_app_data()) }
pub fn find_in(local: &Path, roaming: &Path) -> Vec<Source> {
    let mut found = vec![];
    for (name, dir) in [
        ("Google Chrome", local.join(r"Google\Chrome\User Data")), ("Microsoft Edge", local.join(r"Microsoft\Edge\User Data")), ("Brave", local.join(r"BraveSoftware\Brave-Browser\User Data")),
        ("Opera", roaming.join(r"Opera Software\Opera Stable")), ("Opera GX", roaming.join(r"Opera Software\Opera GX Stable")), ("Vivaldi", local.join(r"Vivaldi\User Data")), ("Chromium", local.join(r"Chromium\User Data")),
    ] {
        if !dir.is_dir() { continue }
        let state: Value = std::fs::read(dir.join("Local State")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        for p in std::iter::once(dir.clone()).chain(folders(&dir)) {
            if !p.join("History").is_file() && !p.join("Bookmarks").is_file() { continue }
            let key = leaf(&p); if key == "System Profile" || key == "Guest Profile" { continue }
            let profile = state["profile"]["info_cache"][&key]["name"].as_str().map(String::from).unwrap_or_else(|| if p == dir || key == "Default" { String::new() } else { key.clone() });
            found.push(Source { id: format!("{name}|{key}"), browser: name.into(), profile, dir: p, firefox: false });
        }
    }
    for (name, dir) in [("Firefox", roaming.join(r"Mozilla\Firefox")), ("Zen", roaming.join("zen"))] {
        for p in folders(&dir.join("Profiles")) {
            if !std::fs::metadata(p.join("places.sqlite")).is_ok_and(|m| m.len() > 0) { continue }
            let key = leaf(&p); let profile = key.split_once('.').map_or(key.as_str(), |x| x.1).to_string();
            found.push(Source { id: format!("{name}|{key}"), browser: name.into(), profile, dir: p, firefox: true });
        }
    }
    found
}

/// Works on a temporary copy, so the other browser can stay open and its files are never changed.
fn with_copy<T>(db: &Path, f: impl FnOnce(&Sqlite) -> Res<T>) -> Res<T> {
    let tmp = paths::data().join(format!("import-{}", new_id())); std::fs::create_dir_all(&tmp).map_err(say)?;
    let r = (|| {
        for ext in ["", "-wal", "-journal"] {
            let mut from = db.as_os_str().to_owned(); from.push(ext); let from = PathBuf::from(from); if !from.exists() { continue }
            let mut i = std::fs::File::open(&from).map_err(|e| format!("busy: {e}"))?; let mut o = std::fs::File::create(tmp.join(format!("db{ext}"))).map_err(say)?;
            std::io::copy(&mut i, &mut o).map_err(|e| format!("busy: {e}"))?;
        }
        f(&Sqlite::open(&tmp.join("db"))?)
    })();
    let _ = std::fs::remove_dir_all(&tmp); r
}
/// Chrome counts microseconds from 1601.
fn chrome_time(t: i64) -> i64 { t / 1000 - 11_644_473_600_000 }

pub fn run(s: &Source, want: Want) -> Outcome {
    let mut r = Outcome::default(); let mut problems = vec![];
    let mut attempt = |what: &str, out: &mut i32, f: &dyn Fn() -> Res<i32>| match f() {
        Ok(n) => *out = n,
        Err(e) => { paths::log(format!("Import {what}: {e}")); problems.push(if e.starts_with("busy") { format!("Couldn't read the {what}. Close {} and try again.", s.browser) } else { format!("Couldn't read the {what}.") }) }
    };
    if s.firefox {
        let places = s.dir.join("places.sqlite");
        if want.bookmarks { attempt("bookmarks", &mut r.bookmarks, &|| with_copy(&places, firefox_bookmarks)) }
        if want.history { attempt("history", &mut r.history, &|| history::import(with_copy(&places, |q| q.query("SELECT p.url,p.title,v.visit_date FROM moz_historyvisits v JOIN moz_places p ON p.id=v.place_id WHERE p.hidden=0", &[], |x| Entry { url: x.str(0), title: x.str(1), time: x.int(2) / 1000, ..Default::default() }))?)) }
    } else {
        let (hist, marks) = (s.dir.join("History"), s.dir.join("Bookmarks"));
        if want.bookmarks && marks.is_file() {
            attempt("bookmarks", &mut r.bookmarks, &|| {
                let j: Value = serde_json::from_slice(&std::fs::read(&marks).map_err(|e| format!("busy: {e}"))?).map_err(say)?; let roots = &j["roots"];
                let mut other = convert(&roots["other"]).unwrap_or_else(|| Bookmark::folder(""));
                if let Some(b) = convert(&roots["synced"]).filter(|b| !b.kids().is_empty()) { other.children.get_or_insert_default().push(b) }
                Ok(bookmarks::merge(convert(&roots["bookmark_bar"]), Some(other)))
            })
        }
        // 3 and 4 are frames inside pages, not places someone went
        if want.history && hist.is_file() { attempt("history", &mut r.history, &|| history::import(with_copy(&hist, |q| q.query("SELECT u.url,u.title,v.visit_time FROM visits v JOIN urls u ON u.id=v.url WHERE u.hidden=0 AND (v.transition&255) NOT IN (3,4)", &[], |x| Entry { url: x.str(0), title: x.str(1), time: chrome_time(x.int(2)), ..Default::default() }))?)) }
        if want.downloads && hist.is_file() { attempt("downloads", &mut r.downloads, &|| Ok(downloads::import(with_copy(&hist, |q| q.query("SELECT target_path,tab_url,total_bytes,start_time FROM downloads WHERE state=1 AND target_path<>'' ORDER BY start_time DESC LIMIT 300", &[], |x| downloads::Item { path: x.str(0), url: x.str(1), total: x.int(2), received: x.int(2), time: chrome_time(x.int(3)), state: "done".into(), ..Default::default() }))?))) }
    }
    if want.shortcuts { r.shortcuts = top_sites() }
    r.problems = problems; r
}

fn convert(n: &Value) -> Option<Bookmark> {
    let o = n.as_object()?; let s = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or("");
    if s("type") == "url" { return Some(Bookmark::link(s("name"), s("url"))) }
    let mut f = Bookmark::folder(s("name")); f.children = Some(o.get("children").and_then(Value::as_array).into_iter().flatten().filter_map(convert).collect()); Some(f)
}
fn firefox_bookmarks(q: &Sqlite) -> Res<i32> {
    struct R { id: i64, parent: i64, kind: i64, title: String, url: String, guid: String }
    let rows = q.query("SELECT b.id,b.parent,b.type,b.title,p.url,b.guid FROM moz_bookmarks b LEFT JOIN moz_places p ON p.id=b.fk ORDER BY b.parent,b.position", &[], |x| R { id: x.int(0), parent: x.int(1), kind: x.int(2), title: x.str(3), url: x.str(4), guid: x.str(5) })?;
    fn build(rows: &[R], id: i64, title: &str, depth: u32) -> Bookmark {
        let mut f = Bookmark::folder(title); if depth > 50 { return f }
        f.children = Some(rows.iter().filter(|r| r.parent == id && r.id != id).filter_map(|r| match r.kind { 2 => Some(build(rows, r.id, &r.title, depth + 1)), 1 => Some(Bookmark::link(&r.title, &r.url)), _ => None }).collect()); f
    }
    let root = |guid: &str| build(&rows, rows.iter().find(|r| r.guid == guid).map_or(-1, |r| r.id), "", 0);
    let mut other = root("unfiled_____"); other.children.get_or_insert_default().extend(root("menu________").children.into_iter().flatten());
    Ok(bookmarks::merge(Some(root("toolbar_____")), Some(other)))
}
/// Puts the most visited sites on the new tab page, one per site, after any the person already has.
fn top_sites() -> i32 {
    let mut have: HashSet<String> = settings::cur().shortcuts.iter().map(|x| omnibox::host_of(&x.url)).collect(); let mut n = 0;
    for h in history::top(300) {
        if settings::cur().shortcuts.len() >= 10 { break }
        let host = omnibox::host_of(&h.url); let Some(url) = omnibox::origin(&h.url) else { continue };
        if host.starts_with("accounts.") || host == "localhost" || !omnibox::is_domain(&h.url) || !have.insert(host.clone()) { continue }
        let mut c = host.split('.').next().unwrap_or("").chars(); let title = c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default();
        settings::edit().shortcuts.push(Shortcut { id: new_id(), title, url }); n += 1;
    }
    if n > 0 { settings::touch("shortcuts") } n
}

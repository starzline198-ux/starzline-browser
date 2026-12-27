//! The only door between starzline:// pages and the program. Each request names a command from this list;
//! messages from anything other than our own pages are dropped before they get here.
use super::com::{h, text};
use super::{env, extensions, lifecycle, measure, shield, tab::Tab};
use crate::ai::client;
use crate::core::{passwords, Res, accounts, bookmarks, commands, downloads, favicons, fileicon, history, now, omnibox::{self, host_of}, paths, settings, shell, suggest};
use crate::ui::{dialogs, panels, theme, window::Window};
use crate::{app, exec, import};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::Interface;

// the password file read last, so it can be deleted when asked
thread_local! { static BROUGHT: RefCell<Option<std::path::PathBuf>> = const { RefCell::new(None) }; }
/// A private window's pages may not see or change what's saved.
const PRIVATE_OK: &[&str] = &["init", "go", "suggest", "open", "settings.get", "downloads", "ready", "downloads.do", "downloads.icon", "downloads.drag", "memory", "memory.do"];
/// Mistakes a person can put right start with this, and aren't worth logging.
fn oops<T>(s: &str) -> Res<T> { Err(s.into()) }

/// What every page starts with. It's written into the page itself, which saves asking for it.
pub fn first_words(private: bool) -> Value { json!({"settings": if private { Value::Null } else { settings::to_json() }, "engine": settings::engine_name(), "version": app::VERSION, "runtime": env::runtime_version(), "isPrivate": private}) }

pub fn handle(t: &Rc<Tab>, message: String) {
    let t = t.clone(); // answered after the page's own event has finished, because some answers open windows
    exec::post(move || exec::spawn(async move {
        let m: Value = serde_json::from_str(&message).unwrap_or_default(); let name = m["cmd"].as_str().unwrap_or(""); let r = if t.private && !PRIVATE_OK.contains(&name) { oops("Not available here") } else { run(&t, name, &m["args"]).await };
        let o = match r { Ok(v) => json!({"id": m["id"], "result": v}), Err(e) => json!({"id": m["id"], "error": e}) }; if let Some(c) = t.core() && text(|p| unsafe { c.Source(p) }).starts_with("starzline://") { let _ = unsafe { c.PostWebMessageAsJson(&h(&o.to_string())) }; }
    }));
}

fn s(v: &Value) -> &str { v.as_str().unwrap_or("") }
fn entry(e: &history::Entry) -> Value { json!({"id": e.id, "url": e.url, "title": e.title, "time": e.time, "shown": omnibox::display(&e.url)}) }
fn list(v: Vec<history::Entry>) -> Value { v.iter().map(entry).collect() }
fn to_json(v: impl serde::Serialize) -> Res<Value> { serde_json::to_value(v).map_err(|e| e.to_string()) }
fn web(typed: &str) -> Res<String> { let r = omnibox::resolve(typed, false); if r.search || !omnibox::is_web_url(&r.url) { oops("That isn't a web address") } else { Ok(r.url) } }
fn wants(a: &Value, k: &str) -> bool { a["what"].as_array().is_some_and(|l| l.iter().any(|x| x == k)) }
thread_local! { static CHOSEN: RefCell<Option<extensions::Found>> = const { RefCell::new(None) }; } // picked, and waiting for a yes
async fn found_in(source: &str) -> Vec<extensions::Found> { let id = source.to_string(); exec::background(move || import::find().into_iter().find(|x| x.id == id && !x.firefox).map(|x| extensions::find(&x.dir)).unwrap_or_default()).await.unwrap_or_default() }
fn show_in_front(w: &Rc<Window>, f: impl FnOnce(&Rc<Window>)) { f(w); w.show_in_front() }

async fn run(t: &Rc<Tab>, name: &str, a: &Value) -> Res<Value> {
    let gone = || "That tab has been closed".to_string(); let w = t.window().ok_or_else(gone)?; let owner = Some(w.hwnd()); let profile = || t.core().ok_or_else(gone).and_then(|c| env::profile(&c).map_err(|e| e.message()));
    Ok(match name {
        "init" => first_words(t.private),
        "settings.get" => if t.private { Value::Null } else { settings::to_json() }, "settings.set" => { settings::set(s(&a["key"]), a["value"].clone())?; settings::to_json() }
        "theme" => { let [accent, on, words] = theme::accent_hex(false); json!({"look": theme::look(), "accent": accent, "onAccent": on, "accentText": words}) } "engines" => settings::ENGINES.iter().map(|e| json!({"id": e.0, "name": e.1})).collect(),
        "go" => { let r = omnibox::resolve(s(&a["text"]), false); if a["newTab"] == true { w.open_tab(Some(&r.url), true, Some(t)); } else { t.go(r, true) } Value::Null }
        "open" => { w.open_internal(s(&a["page"])); Value::Null } "run" => { let c = s(&a["command"]); if ["newPrivate", "assistant", "suspendOthers", "newTab"].contains(&c) { w.run(c) } Value::Null }
        "suggest" => {
            let q = s(&a["text"]).to_string(); if q.trim().is_empty() { return Ok(json!([])) } let local: Vec<_> = if t.private { vec![] } else { suggest::local(&q, &[]).into_iter().skip(1).take(3).collect() }; let online = if !t.private && suggest::may_send(&q) { suggest::online(q).await } else { vec![] };
            let kind = |k| match k { suggest::Kind::Go => "go", suggest::Kind::Search => "search", suggest::Kind::History => "history", suggest::Kind::Bookmark => "bookmark", suggest::Kind::Tab => "tab" }; online.iter().take(5).map(|q| json!({"kind": "search", "text": q, "url": settings::search_url(q), "detail": ""})).chain(local.iter().map(|l| json!({"kind": kind(l.kind), "text": l.text, "url": l.url, "detail": l.detail}))).collect()
        }
        // new tab page
        "recent" => { let mut seen = HashSet::new(); list(history::recent(60).into_iter().filter(|e| !e.url.starts_with("https://www.google.com/search") && seen.insert(host_of(&e.url))).take(6).collect()) }
        "background.pick" => {
            let Some(f) = dialogs::open_file(owner, &[("Pictures", "*.jpg;*.jpeg;*.png;*.bmp;*.webp;*.gif")], "Choose a background") else { return Ok(false.into()) }; let to = paths::file("background.img"); exec::background(move || favicons::shrink(&f, &to, 2560)).await.unwrap_or_else(|| oops("That picture couldn't be opened"))?; settings::set("background", "image".into())?; true.into()
        }
        "update.check" => crate::update::check().await.into(),
        // history
        "history" => list(history::search(s(&a["text"]), a["from"].as_i64().unwrap_or(0), a["to"].as_i64().unwrap_or(0), 150, a["offset"].as_i64().unwrap_or(0))), "history.delete" => { for i in a["ids"].as_array().into_iter().flatten().filter_map(Value::as_i64) { history::delete_visit(i) } Value::Null }
        // bookmarks
        "bookmarks" => to_json(&*bookmarks::root())?, "bookmarks.search" => to_json(bookmarks::search(s(&a["text"]), 200))?, "bookmarks.add" => { let u = a["url"].as_str().map(web).transpose()?; to_json(bookmarks::add(s(&a["title"]), u.as_deref(), s(&a["folder"]))?)? }
        "bookmarks.edit" => { let u = a["url"].as_str().map(web).transpose()?; bookmarks::edit(s(&a["id"]), a["title"].as_str(), u.as_deref())?; Value::Null } "bookmarks.remove" => { bookmarks::remove(s(&a["id"])); Value::Null } "bookmarks.move" => { bookmarks::move_to(s(&a["id"]), s(&a["folder"]), a["index"].as_i64().unwrap_or(-1) as i32); Value::Null }
        "bookmarks.importFile" => { let Some(f) = dialogs::open_file(owner, &[("Bookmark files", "*.html;*.htm")], "") else { return Ok(Value::Null) }; let b = std::fs::read(f).map_err(|e| e.to_string())?; bookmarks::merge(None, Some(bookmarks::parse_html(&String::from_utf8_lossy(&b)))).into() }
        "bookmarks.exportFile" => { let Some(f) = dialogs::save_file(owner, Path::new("Starzline bookmarks.html"), &[("Bookmark file", "*.html")]) else { return Ok(false.into()) }; std::fs::write(f, bookmarks::to_html()).map_err(|e| e.to_string())?; true.into() }
        // downloads
        "downloads" => downloads::all().iter().filter(|d| d.private == t.private).take(300).map(|d| json!({"id": d.id, "name": d.name(), "url": d.url, "state": d.state, "time": d.time, "canResume": d.can_resume, "there": d.state != "done" || std::path::Path::new(&d.path).exists(), "status": panels::download_status(d), "done": if d.total > 0 { d.received as f64 / d.total as f64 } else { 0.0 }, "site": host_of(&d.url)})).collect(),
        "downloads.do" => { let id = s(&a["id"]); if downloads::find(id).is_some_and(|d| d.private == t.private) { downloads::act(id, s(&a["action"])) } Value::Null } "ready" => { crate::core::paths::mark("page drawn"); Value::Null }
        "downloads.clear" => { downloads::clear_finished(); Value::Null }
        "downloads.icon" => { let Some(d) = downloads::find(s(&a["id"])).filter(|d| d.private == t.private) else { return Ok(Value::Null) }; fileicon::fetch(&d.path).await.map(|p| fileicon::data_url(&p)).into() }
        "downloads.drag" => { if let Some(d) = downloads::find(s(&a["id"])).filter(|d| d.private == t.private && d.state == "done") && let Some(h) = owner { exec::post(move || { shell::drag_file(h, &d.path); }) } Value::Null }
        "downloads.folder" => { if let Some(f) = dialogs::open_folder(owner, &downloads::folder(), "Save downloads in") { settings::set("downloadPath", f.to_string_lossy().into_owned().into())? } downloads::folder().to_string_lossy().into_owned().into() } "downloads.where" => downloads::folder().to_string_lossy().into_owned().into(),
        // memory
        "memory" => {
            let m = measure::measure(true).await; let all = app::all_tabs(); let tabs: Vec<_> = all.iter().filter(|x| x.private == t.private).map(|x| { let r = m.tabs.get(&x.id); let u = x.address(); json!({"id": x.id, "title": x.display_title(), "url": u, "host": if x.is_internal() { "Starzline".into() } else { host_of(&u) }, "state": if x.is_active() { "active" } else { x.state.get().name() }, "bytes": r.map(|r| r.bytes), "shared": r.is_some_and(|r| r.shared), "before": x.before.get(), "busy": if x.awake() { x.busy(false) } else { None }, "me": x.id == t.id}) }).collect();
            json!({"total": m.total, "ramTotal": m.ram_total, "ramAvailable": m.ram_available, "time": m.time, "samples": measure::samples(), "processes": m.processes, "tabs": tabs, "hidden": all.iter().filter(|x| x.private != t.private).count()})
        }
        "memory.do" => {
            let what = s(&a["action"]); if what == "suspendAll" { return Ok(lifecycle::suspend_all().await.into()) } let mine: Vec<_> = app::all_tabs().into_iter().filter(|y| y.private == t.private).collect(); let x = mine.iter().find(|y| Some(y.id as i64) == a["id"].as_i64()).cloned();
            match (what, x) {
                ("suspend", None) => "That tab has been closed".into(), ("suspend", Some(x)) => if let Some(why) = x.busy(true) { why.into() } else if x.suspend(true, false).await { Value::Null } else if x.unsent_typing() { "It has text you haven't sent".into() } else { "The page didn't respond".into() },
                ("restore", Some(x)) => { x.ensure(true).await?; lifecycle::wake(); Value::Null } ("restoreAll", _) => { for y in mine.iter().filter(|y| !y.awake() && !y.url.borrow().is_empty()) { y.ensure(true).await?; } lifecycle::wake(); Value::Null }
                ("close", Some(x)) => { if let Some(w) = x.window() { w.close_tab(&x, false) } Value::Null } ("show", Some(x)) => { if let Some(w) = x.window() { show_in_front(&w, |w| w.activate(&x)) } Value::Null } _ => Value::Null,
            }
        }
        // passwords: names and sites only, never the passwords themselves
        "passwords" => json!(passwords::list()?.into_iter().map(|(site, user)| json!({"site": site, "user": user})).collect::<Vec<_>>()),
        "passwords.import" => {
            let Some(f) = dialogs::open_file(owner, &[("Password file", "*.csv")], "Choose the password file") else { return Ok(Value::Null) }; let b = std::fs::read(&f).map_err(|e| e.to_string())?; let (l, left) = passwords::read(&String::from_utf8_lossy(&b))?; let read = l.len(); let new = passwords::add(l)?;
            let name = f.file_name().unwrap_or_default().to_string_lossy().into_owned(); BROUGHT.set(Some(f)); json!({"read": read, "new": new, "left": left, "file": name})
        }
        "passwords.deleteFile" => { let Some(f) = BROUGHT.take() else { return oops("Choose the file first") }; std::fs::remove_file(f).map_err(|e| e.to_string())?; Value::Null }
        "passwords.remove" => { passwords::remove(s(&a["site"]), s(&a["user"]))?; Value::Null }
        // privacy
        "clear" => {
            let hours = a["hours"].as_f64().unwrap_or(0.0); let all = hours <= 0.0; let from = if all { 0 } else { now() - (hours * 3_600_000.0) as i64 }; let mut k = COREWEBVIEW2_BROWSING_DATA_KINDS(0);
            if wants(a, "history") { history::clear(from, 0); k |= COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY; if all { favicons::clear() } } if wants(a, "downloads") { downloads::clear_finished() } if wants(a, "cookies") { accounts::clear(); if all { crate::core::zoom::forget() } }
            for (n, v) in [("cookies", COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE), ("cache", COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE | COREWEBVIEW2_BROWSING_DATA_KINDS_CACHE_STORAGE), ("passwords", COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE), ("autofill", COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL)] { if wants(a, n) { k |= v } }
            if wants(a, "passwords") { passwords::forget(from)? }
            if k.0 != 0 { let p = profile()?.cast::<ICoreWebView2Profile2>().map_err(|e| e.message())?; let (from, to) = (from as f64 / 1000.0, now() as f64 / 1000.0 + 60.0); ask!(done ClearBrowsingDataCompletedHandler, |cb| p.ClearBrowsingDataInTimeRange(k, from, to, &cb)).map_err(|e| e.message())? } Value::Null
        }
        "cookies" => { let v = t.core().ok_or_else(gone)?; let mut n = BTreeMap::new(); for c in panels::cookies(&v, "").await { *n.entry(text(|p| unsafe { c.Domain(p) }).trim_start_matches('.').to_string()).or_insert(0) += 1 } n.iter().map(|(k, c)| json!({"site": k, "count": c})).collect() }
        "cookies.remove" => { let v = t.core().ok_or_else(gone)?; let l: Vec<_> = panels::cookies(&v, "").await.into_iter().filter(|c| text(|p| unsafe { c.Domain(p) }).trim_start_matches('.') == s(&a["site"])).collect(); panels::delete_cookies(&v, &l); Value::Null }
        "permissions" => { let p = profile()?; panels::permissions(&p).await.iter().filter(|p| !p.0.starts_with("starzline")).map(|p| json!({"site": host_of(&p.0), "origin": p.0, "kind": p.1.0, "name": panels::permission_name(p.1), "allowed": p.2})).collect() }
        "permissions.reset" => { let p = profile()?; panels::forget_permission(&p, s(&a["origin"]), COREWEBVIEW2_PERMISSION_KIND(a["kind"].as_i64().unwrap_or(0) as i32)).await; Value::Null } "defaultBrowser" => { shell::open_uri("ms-settings:defaultapps?registeredAppUser=Starzline"); Value::Null }
        // keyboard
        "keys" => commands::ALL.iter().map(|c| json!({"id": c.0, "name": c.1, "keys": commands::keys_for(c.0), "standard": c.2})).collect(), "keys.set" => { set_keys(s(&a["id"]), s(&a["keys"]))?; Value::Null }
        // extensions
        "extensions" => extensions::list(&profile()?).await?,
        "extensions.choose" => {
            CHOSEN.take(); let f = if s(&a["kind"]) == "file" { dialogs::open_file(owner, &[("Extensions", "*.zip;*.crx")], "Choose the extension you downloaded") } else { dialogs::open_folder(owner, Path::new(""), "Choose the unpacked extension's folder") }; let Some(f) = f else { return Ok(Value::Null) };
            let x = exec::background(move || if f.is_dir() { extensions::Found::read(&f, "") } else { extensions::open_file(&f) }).await.ok_or("It couldn't be read")??; let v = x.json(); if x.too_old() { extensions::tidy(); return oops("It's an older kind of extension that Chromium browsers no longer run") } CHOSEN.set(Some(x)); v
        }
        "extensions.add" => { let r = match CHOSEN.take() { Some(x) if a["yes"] == true => extensions::add(&profile()?, x).await, _ => Ok(()) }; let _ = exec::background(extensions::tidy).await; r?; Value::Null }
        "extensions.found" => found_in(s(&a["source"])).await.iter().map(extensions::Found::json).collect(),
        "extensions.bring" => { let Some(x) = found_in(s(&a["source"])).await.into_iter().find(|x| x.id == s(&a["id"])) else { return oops("It's no longer there") }; extensions::add(&profile()?, x).await?; Value::Null }
        "extensions.toggle" => { for x in shield::extensions(&profile()?).await.map_err(|e| e.message())? { if text(|p| unsafe { x.Id(p) }) == s(&a["id"]) { let on = a["on"] == true; ask!(done BrowserExtensionEnableCompletedHandler, |cb| x.Enable(on, &cb)).map_err(|e| e.message())? } } extensions::refresh(&profile()?).await; Value::Null }
        "extensions.remove" => { extensions::remove(&profile()?, s(&a["id"])).await?; Value::Null }
        "extensions.open" => { if let Some(u) = extensions::page(s(&a["id"]), if a["options"] == true { "options" } else { "popup" }) { w.open_tab(Some(&u), true, Some(t)); } Value::Null }
        // moving in from another browser
        "import.sources" => exec::background(import::find).await.unwrap_or_default().iter().map(|x| json!({"id": x.id, "browser": x.browser, "profile": x.profile, "firefox": x.firefox})).collect(),
        "import.run" => { let all = exec::background(import::find).await.unwrap_or_default(); let Some(x) = all.iter().find(|x| x.id == s(&a["id"])) else { return oops("That browser profile is no longer there") }; to_json(import::run(x, import::Want { bookmarks: wants(a, "bookmarks"), history: wants(a, "history"), downloads: wants(a, "downloads"), shortcuts: wants(a, "shortcuts") }))? }
        "welcome.done" => { settings::edit().welcome_done = true; settings::touch("welcomeDone"); let home = w.home_url(); let t = t.clone(); exec::post(move || t.navigate(&home)); Value::Null }
        // Orb
        "ai" => json!({"providers": client::PROVIDERS.iter().map(|p| json!({"id": p.id, "name": p.name, "url": p.url, "model": p.model, "needsKey": p.needs_key})).collect::<Value>(), "hasKey": client::has_key(), "ready": client::ready(), "baseUrl": client::base_url(), "model": client::model()}),
        "ai.key" => { client::set_key(s(&a["key"]))?; settings::touch("aiProvider"); Value::Null } "ai.models" => client::models().await?.into(),
        "ai.connect" => { exec::spawn(async move { let w1 = w.clone(); match client::connect(move |u| { w1.open_tab(Some(u), true, None); }).await { Ok(()) => w.toast("Orb is connected."), Err(e) if e == client::STOPPED => {} Err(e) => w.toast(&e) } }); Value::Null }
        _ => return oops("Not available here"),
    })
}

fn set_keys(id: &str, keys: &str) -> Res<()> {
    let Some(c) = commands::ALL.iter().find(|c| c.0 == id) else { return oops("Not available here") }; if !allowed_keys(keys, c.2) { return oops("Use Ctrl, Alt or a function key") }
    if let Some(o) = commands::owner(keys).filter(|o| o != id) { return Err(format!("Already used by “{}”", commands::ALL.iter().find(|x| x.0 == o).map_or("switching tabs", |x| x.1))) } { let mut s = settings::edit(); if keys == c.2 { s.keys.shift_remove(id); } else { s.keys.insert(id.into(), keys.into()); } } settings::touch("keys"); Ok(())
}
fn allowed_keys(keys: &str, standard: &str) -> bool {
    let mut p: Vec<_> = keys.split('+').collect(); let last = p.pop().unwrap_or(""); let shape = !last.is_empty() && last.chars().all(|c| c.is_alphanumeric() || c == '_') && p.iter().all(|m| ["Ctrl", "Alt", "Shift"].contains(m)); let f = last.strip_prefix('F').is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())); shape && (p.contains(&"Ctrl") || p.contains(&"Alt") || f || keys == standard)
}

#[cfg(test)]
mod tests {
    #[test] fn shortcuts_need_a_modifier() { for (k, ok) in [("Ctrl+K", true), ("Alt+Shift+X", true), ("F6", true), ("Shift+F6", true), ("K", false), ("Shift+K", false), ("Ctrl+", false), ("Win+K", false), ("Home", true)] { assert_eq!(super::allowed_keys(k, "Home"), ok, "{k}") } }
    #[test] fn private_pages_reach_nothing_saved() { for c in ["history", "bookmarks", "cookies", "clear", "settings.set", "import.run", "ai", "extensions", "downloads.clear"] { assert!(!super::PRIVATE_OK.contains(&c)) } }
}

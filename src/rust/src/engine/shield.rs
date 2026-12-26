//! The built-in ad and tracker blocker. The rules are evaluated by the engine itself, so there is no
//! background script. Turning it off for a site is written into the rules and the engine reloads them.
use super::com::{get, h, text, yes};
use crate::core::{Res, paths, say, settings};
use std::cell::Cell;
use std::path::PathBuf;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::Interface;

pub const NAME: &str = "Starzline Shield";
thread_local! { static WORKING: Cell<bool> = const { Cell::new(false) }; static BUSY: Cell<bool> = const { Cell::new(false) }; static AGAIN: Cell<bool> = const { Cell::new(false) }; }
/// Whether ads and trackers are really being blocked right now, not just switched on.
pub fn working() -> bool { WORKING.get() }
fn source() -> PathBuf { paths::program().join("shield") }

pub async fn extensions(p: &ICoreWebView2Profile) -> windows::core::Result<Vec<ICoreWebView2BrowserExtension>> {
    let p: ICoreWebView2Profile7 = p.cast()?; let list = ask!(ProfileGetBrowserExtensionsCompletedHandler, |cb| p.GetBrowserExtensions(&cb))?; let Some(l) = list else { return Ok(vec![]) };
    Ok((0..get(|n| unsafe { l.Count(n) })).filter_map(|i| unsafe { l.GetValueAtIndex(i) }.ok()).collect())
}
pub async fn add(p: &ICoreWebView2Profile, folder: &str) -> windows::core::Result<Option<ICoreWebView2BrowserExtension>> { let p: ICoreWebView2Profile7 = p.cast()?; let f = h(folder); ask!(ProfileAddBrowserExtensionCompletedHandler, |cb| p.AddBrowserExtension(&f, &cb)) }
pub async fn remove(x: &ICoreWebView2BrowserExtension) -> windows::core::Result<()> { ask!(done BrowserExtensionRemoveCompletedHandler, |cb| x.Remove(&cb)) }

/// Waits for the rules to be in place. Installing them takes seconds the very first time on a slow PC, and next to nothing after that.
pub async fn settled() { while BUSY.get() { crate::exec::sleep(25).await } }

/// Brings the engine's copy of the rules in line with the settings. One at a time; a change meanwhile runs it again.
pub async fn sync(p: ICoreWebView2Profile) {
    if BUSY.replace(true) { AGAIN.set(true); return }
    loop {
        AGAIN.set(false);
        match once(&p).await { Ok(on) => WORKING.set(on), Err(e) => { WORKING.set(false); paths::log(format!("Shield: {e}")) } }
        if !AGAIN.get() { break }
    }
    BUSY.set(false);
}
/// What the installed copy was made from: the rules file, and the sites Shield is off for.
fn stamp() -> Res<String> {
    let m = std::fs::metadata(source().join("rules.json")).map_err(say)?; let when = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos()); Ok(format!("{}|{when}|{}", m.len(), settings::cur().shield_off.join(",")))
}
/// Whether the rules were put in on an earlier run and nothing has changed since, so the engine has them from the start and a first page needn't wait.
pub fn in_place() -> bool { !settings::cur().shield || stamp().is_ok_and(|s| std::fs::read_to_string(paths::file("Shield").join("stamp.txt")).is_ok_and(|f| f == s)) }
async fn once(p: &ICoreWebView2Profile) -> Res<bool> {
    let old: Vec<_> = extensions(p).await.map_err(say)?.into_iter().filter(|x| text(|t| unsafe { x.Name(t) }) == NAME).collect();
    let (on, off) = { let s = settings::cur(); (s.shield, s.shield_off.clone()) };
    if !on { for x in &old { remove(x).await.map_err(say)? } let _ = std::fs::remove_file(paths::file("Shield").join("stamp.txt")); return Ok(false) }
    let dir = paths::file("Shield"); let file = dir.join("stamp.txt"); let stamp = stamp()?;
    if let [x] = &old[..] && yes(|b| unsafe { x.IsEnabled(b) }) && std::fs::read_to_string(&file).is_ok_and(|s| s == stamp) { return Ok(true) }
    for x in &old { remove(x).await.map_err(say)? }
    let to = dir.clone(); crate::exec::background(move || build(&to, &off)).await.ok_or("couldn't start")??;
    add(p, &dir.to_string_lossy()).await.map_err(say)?; std::fs::write(file, stamp).map_err(say)?; Ok(true)
}
fn build(dir: &std::path::Path, off: &[String]) -> Res<()> {
    std::fs::create_dir_all(dir).map_err(say)?; std::fs::copy(source().join("manifest.json"), dir.join("manifest.json")).map_err(say)?;
    let mut rules = std::fs::read_to_string(source().join("rules.json")).map_err(say)?;
    if !off.is_empty() {
        // one top-priority rule lets everything through on pages where Shield is off
        let allow = serde_json::json!({"id": 29999, "priority": 100, "action": {"type": "allowAllRequests"}, "condition": {"requestDomains": off, "resourceTypes": ["main_frame"]}});
        rules = format!("[{allow},{}", rules.trim_start_matches('\u{feff}').trim_start().get(1..).unwrap_or("]"));
    }
    std::fs::write(dir.join("rules.json"), rules).map_err(say)
}

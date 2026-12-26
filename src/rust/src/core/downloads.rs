use super::{Res, jsonfile::JsonFile, new_id, now, paths, settings::{self, or_default}, shell};
use crate::events::{Event, fire};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::time::Instant;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{BytesReceivedChangedEventHandler, StateChangedEventHandler};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    pub id: String,
    #[serde(deserialize_with = "or_default")] pub url: String,
    #[serde(deserialize_with = "or_default")] pub path: String,
    pub error: Option<String>,
    pub total: i64, pub received: i64, pub time: i64,
    /// active | paused | done | failed | cancelled
    pub state: String,
    #[serde(skip)] pub speed: f64,
    #[serde(skip)] pub can_resume: bool,
    #[serde(skip)] pub private: bool,
    #[serde(skip)] pub op: Option<ICoreWebView2DownloadOperation>,
    #[serde(skip)] pub mark: Option<(i64, Instant)>,
}
impl Default for Item {
    fn default() -> Self { Self { id: new_id(), url: String::new(), path: String::new(), error: None, total: 0, received: 0, time: now(), state: "active".into(), speed: 0.0, can_resume: false, private: false, op: None, mark: None } }
}
impl Item {
    pub fn name(&self) -> String { Path::new(&self.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() }
    pub fn running(&self) -> bool { self.state == "active" || self.state == "paused" }
}

thread_local! {
    static FILE: Cell<Option<&'static JsonFile<Vec<Item>>>> = const { Cell::new(None) };
    /// Private downloads, never written to disk.
    static SESSION: RefCell<Vec<Item>> = const { RefCell::new(vec![]) };
}
fn file() -> &'static JsonFile<Vec<Item>> { FILE.get().expect("downloads are loaded first") }

pub fn load() {
    let f = JsonFile::<Vec<Item>>::open(paths::file("downloads.json"), 800);
    for d in f.edit().iter_mut().filter(|d| d.running()) { d.state = "failed".into(); d.error = Some("Starzline closed before this finished".into()) }
    FILE.set(Some(f));
}
pub fn flush() { file().flush() }
/// Newest first.
pub fn all() -> Vec<Item> { let mut v = SESSION.with(|s| s.borrow().clone()); v.extend(file().get().iter().cloned()); v.sort_by_key(|d| std::cmp::Reverse(d.time)); v }
pub fn find(id: &str) -> Option<Item> { change(id, |d| d.clone()) }
fn change<T>(id: &str, f: impl FnOnce(&mut Item) -> T) -> Option<T> {
    SESSION.with(|s| { let mut s = s.borrow_mut(); if let Some(d) = s.iter_mut().find(|d| d.id == id) { return Some(f(d)) } file().edit().iter_mut().find(|d| d.id == id).map(f) })
}
fn touch(private: bool) { if !private { file().changed() } fire(Event::Downloads); }
fn insert(d: Item) { let p = d.private; if p { SESSION.with(|s| s.borrow_mut().insert(0, d)) } else { file().edit().insert(0, d) } touch(p); }

pub fn folder() -> PathBuf {
    let p = PathBuf::from(&settings::cur().download_path);
    if !p.as_os_str().is_empty() && p.is_dir() { p } else { paths::home().join("Downloads") }
}
/// A path in the folder that isn't taken. Only the last part of the name is used, so it can't point anywhere else.
pub fn free_path(folder: &Path, name: &str) -> PathBuf {
    let name = name.rsplit(['/', '\\', ':']).next().filter(|n| !n.is_empty() && !n.chars().all(|c| c == '.')).unwrap_or("download");
    let (stem, ext) = match name.rfind('.') { Some(i) if i > 0 => name.split_at(i), _ => (name, "") };
    let taken = |p: &Path| p.exists() || { let mut c = p.as_os_str().to_owned(); c.push(".crdownload"); Path::new(&c).exists() };
    let mut p = folder.join(name); let mut n = 1;
    while taken(&p) { p = folder.join(format!("{stem} ({n}){ext}")); n += 1 }
    p
}

/// Follows a download the engine has started. `finished` runs when it stops, however it ends.
pub fn track(op: &ICoreWebView2DownloadOperation, private: bool, finished: impl Fn() + 'static) -> Res<Item> {
    use crate::engine::com::{get, text};
    let d = Item { url: text(|p| unsafe { op.Uri(p) }), path: text(|p| unsafe { op.ResultFilePath(p) }), total: get(|p| unsafe { op.TotalBytesToReceive(p) }).max(0), private, op: Some(op.clone()), mark: Some((0, Instant::now())), ..Default::default() };
    let mut token = 0; let id = d.id.clone();
    let progress = BytesReceivedChangedEventHandler::create(Box::new(move |op, _| {
        let Some(op) = op else { return Ok(()) };
        let show = change(&id, |d| {
            d.received = get(|p| unsafe { op.BytesReceived(p) }); let t = get(|p| unsafe { op.TotalBytesToReceive(p) }); if t > 0 { d.total = t }
            let (bytes, at) = d.mark.unwrap_or((0, Instant::now())); let secs = at.elapsed().as_secs_f64();
            if secs < 0.5 { return false } // enough for a smooth number, without redrawing on every packet
            let v = (d.received - bytes) as f64 / secs; d.speed = if d.speed == 0.0 { v } else { d.speed * 0.6 + v * 0.4 }; d.mark = Some((d.received, Instant::now())); true
        });
        if show == Some(true) { fire(Event::Downloads) } Ok(())
    }));
    let id = d.id.clone();
    let state = StateChangedEventHandler::create(Box::new(move |op, _| {
        let Some(op) = op else { return Ok(()) };
        let over = change(&id, |d| {
            d.received = get(|p| unsafe { op.BytesReceived(p) }); d.speed = 0.0;
            match get(|p| unsafe { op.State(p) }) {
                COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => { d.state = "done".into(); d.total = d.received }
                COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED => {
                    let r = get(|p| unsafe { op.InterruptReason(p) }); d.can_resume = get(|p| unsafe { op.CanResume(p) }).as_bool();
                    if r == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED { d.state = "paused".into() } else if r == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED { d.state = "cancelled".into() } else { d.state = "failed".into(); d.error = Some(explain(r).into()) }
                }
                _ => d.state = "active".into(),
            }
            if !d.running() && !d.can_resume { d.op = None }
            !d.running()
        });
        if over == Some(true) { finished() } touch(private); Ok(())
    }));
    unsafe { op.add_BytesReceivedChanged(&progress, &mut token).map_err(super::say)?; op.add_StateChanged(&state, &mut token).map_err(super::say)?; }
    insert(d.clone()); Ok(d)
}

fn explain(r: COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON) -> &'static str {
    match r {
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE => "Not enough disk space",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED => "Windows won't let Starzline save in that folder",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED => "Blocked because it looks dangerous",
        r if (COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED.0..=COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_INVALID_REQUEST.0).contains(&r.0) => "The connection was lost",
        r if (COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FAILED.0..=COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CROSS_ORIGIN_REDIRECT.0).contains(&r.0) => "The website stopped sending the file",
        _ => "Didn't finish",
    }
}

/// Saves a file Orb made and lists it with the other downloads.
pub fn save_made(name: &str, bytes: &[u8]) -> Res<String> {
    let p = free_path(&folder(), name); std::fs::write(&p, bytes).map_err(super::say)?; let path = p.to_string_lossy().into_owned();
    insert(Item { path: path.clone(), total: bytes.len() as i64, received: bytes.len() as i64, state: "done".into(), ..Default::default() }); Ok(path)
}

pub fn act(id: &str, action: &str) {
    let Some(d) = find(id) else { return }; let op = d.op.clone();
    // the engine answers these at once with an event, so nothing here may be holding the list
    match action {
        "pause" => { if let Some(o) = op { let _ = unsafe { o.Pause() }; } change(id, |d| d.state = "paused".into()); }
        "resume" => { if let Some(o) = op { let _ = unsafe { o.Resume() }; } change(id, |d| { d.state = "active".into(); d.mark = Some((d.received, Instant::now())) }); }
        "cancel" => { if let Some(o) = op { let _ = unsafe { o.Cancel() }; } change(id, |d| d.state = "cancelled".into()); }
        "open" => if Path::new(&d.path).exists() { shell::open_file(&d.path) } else { change(id, |d| d.error = Some("This file was moved or deleted".into())); },
        "folder" => shell::show_in_folder(&d.path),
        "remove" if !d.running() => { SESSION.with(|s| s.borrow_mut().retain(|x| x.id != id)); file().edit().retain(|x| x.id != id) }
        _ => {}
    }
    touch(d.private);
}
pub fn clear_finished() { SESSION.with(|s| s.borrow_mut().retain(Item::running)); file().edit().retain(Item::running); touch(false); }
pub fn forget_private() { SESSION.with(|s| s.borrow_mut().retain(Item::running)); fire(Event::Downloads); }
pub fn import(items: Vec<Item>) -> i32 {
    let mut n = 0; { let mut f = file().edit(); for d in items { if !f.iter().any(|x| x.time == d.time && x.path == d.path) { f.push(d); n += 1 } } } touch(false); n
}

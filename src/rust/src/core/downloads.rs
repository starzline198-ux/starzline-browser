use super::{Res, jsonfile::JsonFile, new_id, now, paths, settings::{self, or_default}, shell};
use crate::events::{Event, fire};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};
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
    /// Every byte came, but Microsoft's check hadn't cleared it, and opening it would run something. That asks first.
    #[serde(default)] pub unsure: bool,
    #[serde(skip)] pub speed: f64,
    #[serde(skip)] pub can_resume: bool,
    #[serde(skip)] pub private: bool,
    #[serde(skip)] pub op: Option<ICoreWebView2DownloadOperation>,
    #[serde(skip)] pub mark: Option<(i64, Instant)>,
    /// We're finishing this one ourselves, so what the engine says about it no longer counts.
    #[serde(skip)] pub taken: bool,
    #[serde(skip)] pub over: Option<Rc<dyn Fn()>>, #[serde(skip)] pub watched: bool,
}
impl Default for Item {
    fn default() -> Self { Self { id: new_id(), url: String::new(), path: String::new(), error: None, total: 0, received: 0, time: now(), state: "active".into(), unsure: false, speed: 0.0, can_resume: false, private: false, op: None, mark: None, taken: false, over: None, watched: false } }
}
impl Item {
    pub fn name(&self) -> String { Path::new(&self.path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() }
    /// Whether opening it runs something. These get a little longer for Microsoft's answer to arrive.
    pub fn program(&self) -> bool { Path::new(&self.path).extension().is_some_and(|e| ["exe", "msi", "msix", "msixbundle", "appx", "appxbundle", "appinstaller", "bat", "cmd", "com", "scr", "pif", "ps1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "lnk", "reg", "jar", "cpl", "dll", "iso", "img", "vhd", "vhdx", "chm", "url", "msp", "msc", "scf", "inf", "gadget", "application", "appref-ms", "library-ms", "search-ms", "settingcontent-ms", "xll", "docm", "xlsm", "xlsb", "xlam", "pptm", "diagcab", "rdp", "py", "pyw"].iter().any(|x| e.eq_ignore_ascii_case(x))) }
    pub fn running(&self) -> bool { self.state == "active" || self.state == "paused" }
    /// The engine sometimes says 0 again once it has everything, so a count never drops back to nothing.
    fn arrived(&mut self, bytes: i64) { if bytes > 0 || self.received == 0 { self.received = bytes } }
    /// Every byte is here, but the engine is still checking the file.
    pub fn checking(&self) -> bool { self.state == "active" && self.total > 0 && self.received >= self.total }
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
/// Where to save a file the engine wants to put at `theirs`. The engine has already picked a free name, and may have put an empty file there to hold it, which isn't a reason to pick another.
pub fn path_for(folder: &Path, theirs: &str) -> PathBuf {
    let p = Path::new(theirs); let held = |m: std::fs::Metadata| m.is_file() && m.len() == 0 && m.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d < Duration::from_secs(10));
    if p.parent() == Some(folder) && std::fs::symlink_metadata(p).map_or(true, held) { p.into() } else { free_path(folder, theirs) }
}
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
    let d = Item { url: text(|p| unsafe { op.Uri(p) }), path: text(|p| unsafe { op.ResultFilePath(p) }), total: get(|p| unsafe { op.TotalBytesToReceive(p) }).max(0), private, op: Some(op.clone()), mark: Some((0, Instant::now())), over: Some(Rc::new(finished)), ..Default::default() };
    let mut token = 0; let id = d.id.clone();
    let progress = BytesReceivedChangedEventHandler::create(Box::new(move |op, _| {
        let Some(op) = op else { return Ok(()) };
        let show = change(&id, |d| {
            if d.taken { return false } // the engine is letting go of it, and would count back to nothing
            d.arrived(get(|p| unsafe { op.BytesReceived(p) })); let t = get(|p| unsafe { op.TotalBytesToReceive(p) }); if t > 0 { d.total = t } if d.checking() { d.speed = 0.0; return true }
            let (bytes, at) = d.mark.unwrap_or((0, Instant::now())); let secs = at.elapsed().as_secs_f64();
            if secs < 0.5 { return false } // enough for a smooth number, without redrawing on every packet
            let v = (d.received - bytes) as f64 / secs; d.speed = if d.speed == 0.0 { v } else { d.speed * 0.6 + v * 0.4 }; d.mark = Some((d.received, Instant::now())); true
        });
        if show == Some(true) { fire(Event::Downloads) } Ok(())
    }));
    let id = d.id.clone(); let state = StateChangedEventHandler::create(Box::new(move |op, _| { if let Some(op) = op { settle(&id, &op) } Ok(()) }));
    unsafe { op.add_BytesReceivedChanged(&progress, &mut token).map_err(super::say)?; op.add_StateChanged(&state, &mut token).map_err(super::say)?; }
    insert(d.clone()); watch(d.id.clone()); Ok(d)
}
/// Takes over what the engine says about a download that has finished, stopped or started again.
fn settle(id: &str, op: &ICoreWebView2DownloadOperation) {
    use crate::engine::com::get;
    if change(id, |d| d.taken) != Some(false) { return }
    let end = change(id, |d| {
        d.received = get(|p| unsafe { op.BytesReceived(p) }); d.speed = 0.0;
        match get(|p| unsafe { op.State(p) }) {
            COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => { d.state = "done".into(); d.total = d.received }
            COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED => {
                let r = get(|p| unsafe { op.InterruptReason(p) }); d.can_resume = get(|p| unsafe { op.CanResume(p) }).as_bool();
                if r == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED { d.state = "paused".into() } else if r == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED { d.state = "cancelled".into() } else { d.state = "failed".into(); d.error = Some(explain(r).into()) }
            }
            _ => d.state = "active".into(),
        }
        if !d.running() && !d.can_resume { d.op = None } (d.private, if d.running() { None } else { d.over.clone() })
    });
    if let Some((private, over)) = end { if let Some(f) = over { f() } touch(private) } watch(id.into());
}
/// Looks at a running download now and then. A small file can arrive before we're listening, so its events are never heard, and the engine keeps hold of programs it doesn't know until someone answers a question it has no window for.
fn watch(id: String) {
    use crate::engine::com::get;
    if change(&id, |d| !d.running() || std::mem::replace(&mut d.watched, true)) != Some(false) { return }
    crate::exec::spawn(async move {
        let mut whole = 0;
        loop {
            crate::exec::sleep(500).await; let Some(d) = find(&id) else { return }; let Some(op) = d.op.filter(|_| d.state == "active" || d.state == "paused") else { change(&id, |d| d.watched = false); return };
            if d.state == "active" && get(|p| unsafe { op.State(p) }) != COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS { settle(&id, &op); continue }
            let (got, total) = (get(|p| unsafe { op.BytesReceived(p) }), get(|p| unsafe { op.TotalBytesToReceive(p) }));
            let moved = change(&id, |d| { let m = d.received != got; d.arrived(got); if total > 0 { d.total = total } if d.checking() { d.speed = 0.0; whole += 1 } else { whole = 0 } m }); if moved == Some(true) { fire(Event::Downloads) }
            if whole >= if find(&id).is_some_and(|d| d.program()) { 6 } else { 3 } && let Err(e) = take(&id, &op).await { paths::log(format!("Finishing a download: {e}")); whole = -20 }
        }
    })
}
/// Finishes a download whose every byte is here but that the engine is holding on to. The file is still marked as coming from the internet, so Windows checks it when it's opened.
async fn take(id: &str, op: &ICoreWebView2DownloadOperation) -> Res<()> {
    let Some(d) = find(id) else { return Ok(()) }; let from = PathBuf::from(&d.path); if std::fs::metadata(&from).map_err(super::say)?.len() as i64 != d.total { return Err("the file isn't whole yet".into()) }
    // a second name for the same file, so that nothing is lost when the engine lets go of it and deletes the first
    let mut kept = from.clone().into_os_string(); kept.push(format!(".{}.part", new_id())); let kept = PathBuf::from(kept);
    if std::fs::hard_link(&from, &kept).is_err() { let (a, b) = (from.clone(), kept.clone()); if let Some(Err(e)) = crate::exec::background(move || std::fs::copy(a, b)).await { let _ = std::fs::remove_file(&kept); return Err(super::say(e)) } }
    let whole = std::fs::metadata(&kept).is_ok_and(|m| m.len() as i64 == d.total); if !whole || change(id, |d| d.state == "active" && !std::mem::replace(&mut d.taken, true)) != Some(true) { let _ = std::fs::remove_file(&kept); return Ok(()) }
    let mark = if d.private || !d.url.starts_with("http") { "[ZoneTransfer]\r\nZoneId=3\r\n".into() } else { format!("[ZoneTransfer]\r\nZoneId=3\r\nHostUrl={}\r\n", d.url) }; let mut zone = kept.clone().into_os_string(); zone.push(":Zone.Identifier"); if let Err(e) = std::fs::write(zone, mark) { paths::log(format!("Marking a download: {e}")) }
    let _ = unsafe { op.Cancel() }; for _ in 0..40 { if !from.exists() { break } crate::exec::sleep(50).await }
    let to = if from.exists() { free_path(from.parent().unwrap_or(Path::new(".")), &d.name()) } else { from }; let moved = std::fs::rename(&kept, &to); let path = if moved.is_ok() { to } else { kept };
    let over = change(id, |d| { d.path = path.to_string_lossy().into_owned(); d.state = "done".into(); d.unsure = d.program(); d.received = d.total; d.speed = 0.0; d.op = None; d.watched = false; d.over.clone() }).flatten(); if let Some(f) = over { f() } touch(d.private); Ok(())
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
        "resume" => { if let Some(o) = op { let _ = unsafe { o.Resume() }; } change(id, |d| { d.state = "active".into(); d.mark = Some((d.received, Instant::now())) }); watch(id.into()); }
        "cancel" => { if let Some(o) = op { let _ = unsafe { o.Cancel() }; } change(id, |d| d.state = "cancelled".into()); }
        "open" => if Path::new(&d.path).exists() { if d.unsure { let (path, name) = (d.path.clone(), d.name()); crate::exec::post(move || if shell::sure(&format!("Microsoft's safety check didn't clear “{name}”. That happens with files few people download, and with harmful ones.\n\nOpen it only if you trust where it came from. Open it now?")) { shell::open_file(&path) }) } else { shell::open_file(&d.path) } } else { change(id, |d| d.error = Some("This file was moved or deleted".into())); },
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

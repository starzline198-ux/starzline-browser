//! Open windows and tabs, saved a moment after each change so a crash loses almost nothing.
use super::groups::SavedGroup;
use super::{jsonfile::JsonFile, paths, settings::or_default};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct NavEntry { #[serde(deserialize_with = "or_default")] pub url: String, #[serde(deserialize_with = "or_default")] pub title: String }
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedTab {
    #[serde(deserialize_with = "or_default")] pub url: String,
    #[serde(deserialize_with = "or_default")] pub title: String,
    pub pinned: bool, pub muted: bool, pub nav: Vec<NavEntry>, pub index: i32, pub scroll: f64,
    #[serde(skip_serializing_if = "Option::is_none")] pub group: Option<SavedGroup>,
    #[serde(skip_serializing_if = "Option::is_none")] pub split: Option<SavedSplit>,
}
/// That a tab is shown next to another. The other one has the same `id`.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSplit { pub id: String, pub right: bool, pub share: f64 }
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedWindow { pub tabs: Vec<SavedTab>, pub active: i32 }
/// Something that was closed and can be brought back: one tab, a group of them, or a window with all of its tabs.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Gone {
    pub what: SavedWindow, /** Where the tab, or the first of the group, was in its row. A whole window has none. */ pub at: Option<u32>, pub time: i64,
    /** The window a tab was in, or the number the closed window had. Only means something until the program closes. */ #[serde(skip)] pub home: u64, #[serde(skip)] pub id: u64,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionData { pub clean: bool, pub windows: Vec<SavedWindow>, /** Oldest first. Never anything from a private window. */ pub closed: Vec<Gone> }
impl Default for SessionData { fn default() -> Self { Self { clean: true, windows: vec![], closed: vec![] } } }
const KEEP: usize = 50;

thread_local! {
    static FILE: Cell<Option<&'static JsonFile<SessionData>>> = const { Cell::new(None) };
    static PREVIOUS: RefCell<SessionData> = RefCell::default();
    static LIVE: Cell<bool> = const { Cell::new(false) };
    static NEXT: Cell<u64> = const { Cell::new(1) };
}
fn file() -> &'static JsonFile<SessionData> { FILE.get().expect("session is loaded first") }

pub fn load() {
    let f = JsonFile::<SessionData>::open(paths::file("session.json"), 1500);
    PREVIOUS.with(|p| *p.borrow_mut() = f.get().clone());
    { let mut d = f.edit(); d.clean = false; for g in &mut d.closed { g.id = number() } } FILE.set(Some(f));
}
pub fn previous() -> SessionData { PREVIOUS.with(|p| p.borrow().clone()) }
/// From now on, each save asks for the windows that are open.
pub fn collect(f: impl Fn() -> Vec<SavedWindow> + 'static) { file().before_save(move |d| d.windows = f()); LIVE.set(true); file().edit().clean = false; }
/// Leaves the saved windows as they are until `collect` is called again.
pub fn pause() { LIVE.set(false); file().stop_asking(); }
pub fn changed() { if LIVE.get() { file().changed() } }
/// Does nothing while paused: what's on disk is already right, and what has been closed since is only for this run.
pub fn save(clean: bool) { if LIVE.get() { file().edit().clean = clean; file().flush(); } }

/// A number nothing else has, for windows and closed things.
pub fn number() -> u64 { NEXT.replace(NEXT.get() + 1) }
/// Remembers something that was closed. Gives the number to ask for it by.
pub fn gone(mut g: Gone) -> u64 { g.id = number(); let id = g.id; { let mut d = file().edit(); d.closed.push(g); let over = d.closed.len().saturating_sub(KEEP); d.closed.drain(..over); } changed(); id }
/// The last few things closed, newest first.
pub fn recent(n: usize) -> Vec<Gone> { file().get().closed.iter().rev().take(n).cloned().collect() }
/// Takes one off the list to bring it back: the one asked for, or the newest.
pub fn take(id: Option<u64>) -> Option<Gone> { let g = pick(&mut file().edit().closed, id); if g.is_some() { changed() } g }
pub fn pick(l: &mut Vec<Gone>, id: Option<u64>) -> Option<Gone> { match id { None => l.pop(), Some(id) => l.iter().position(|g| g.id == id).map(|i| l.remove(i)) } }
/// Tabs closed in one window now belong to another, because its tabs moved there or it was brought back.
pub fn rehome(from: u64, to: u64) { if from != 0 { for g in file().edit().closed.iter_mut().filter(|g| g.home == from) { g.home = to } } }
/// Part of clearing history: forgets what was closed since then.
pub fn forget(since: i64) { file().edit().closed.retain(|g| g.time < since); wipe() }
/// Forgets closed tabs at these addresses, and takes the addresses out of what the others can go back to.
pub fn forget_urls(urls: &[String]) { without(&mut file().edit().closed, urls); wipe() }
fn without(l: &mut Vec<Gone>, urls: &[String]) {
    let out = |u: &String| urls.contains(u);
    for g in l.iter_mut() {
        let front = g.what.active.max(0) as usize; let before = g.what.tabs.iter().take(front).filter(|t| out(&t.url)).count(); g.what.active = (front - before.min(front)) as i32; g.what.tabs.retain(|t| !out(&t.url));
        for t in &mut g.what.tabs { let i = t.index.max(0) as usize; let before = t.nav.iter().take(i).filter(|n| out(&n.url)).count(); t.nav.retain(|n| !out(&n.url)); t.index = (i - before.min(i)) as i32 }
    }
    l.retain(|g| !g.what.tabs.is_empty())
}
/// Twice, because the file before this one is kept as a spare.
fn wipe() { if LIVE.get() { file().flush(); file().flush() } }

#[cfg(test)]
mod tests {
    use super::*;
    fn tab(u: &str, nav: &[&str], index: i32) -> SavedTab { SavedTab { url: u.into(), nav: nav.iter().map(|n| NavEntry { url: n.to_string(), ..Default::default() }).collect(), index, ..Default::default() } }
    #[test] fn forgetting_an_address_takes_it_out_of_everything_closed() {
        let mut l = vec![Gone { what: SavedWindow { tabs: vec![tab("a", &["a"], 0)], active: 0 }, at: Some(0), id: 1, ..Default::default() }, Gone { what: SavedWindow { tabs: vec![tab("a", &["a"], 0), tab("b", &["a", "c", "b"], 2)], active: 1 }, id: 2, ..Default::default() }];
        without(&mut l, &["a".to_string()]); assert_eq!(l.len(), 1); let w = &l[0].what; assert_eq!((w.tabs.len(), w.active, w.tabs[0].index, w.tabs[0].nav.len()), (1, 0, 1, 2)); assert_eq!(w.tabs[0].nav[1].url, "b");
    }
    #[test] fn the_newest_comes_back_first_unless_one_is_asked_for() { let mut l: Vec<Gone> = (1..=3).map(|id| Gone { id, ..Default::default() }).collect(); assert_eq!(pick(&mut l, Some(1)).unwrap().id, 1); assert_eq!(pick(&mut l, None).unwrap().id, 3); assert!(pick(&mut l, Some(9)).is_none()); assert_eq!(l.len(), 1) }
    #[test] fn a_file_from_before_still_opens() { let d: SessionData = serde_json::from_str(r#"{"clean":true,"windows":[{"tabs":[{"url":"https://a.example/"}],"active":0}]}"#).unwrap(); assert!(d.closed.is_empty() && d.windows.len() == 1) }
}

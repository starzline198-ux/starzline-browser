//! Open windows and tabs, saved a moment after each change so a crash loses almost nothing.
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
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedWindow { pub tabs: Vec<SavedTab>, pub active: i32 }
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionData { pub clean: bool, pub windows: Vec<SavedWindow> }
impl Default for SessionData { fn default() -> Self { Self { clean: true, windows: vec![] } } }

thread_local! {
    static FILE: Cell<Option<&'static JsonFile<SessionData>>> = const { Cell::new(None) };
    static PREVIOUS: RefCell<SessionData> = RefCell::default();
    static LIVE: Cell<bool> = const { Cell::new(false) };
}
fn file() -> &'static JsonFile<SessionData> { FILE.get().expect("session is loaded first") }

pub fn load() {
    let f = JsonFile::<SessionData>::open(paths::file("session.json"), 1500);
    PREVIOUS.with(|p| *p.borrow_mut() = f.get().clone());
    f.edit().clean = false; FILE.set(Some(f));
}
pub fn previous() -> SessionData { PREVIOUS.with(|p| p.borrow().clone()) }
/// From now on, each save asks for the windows that are open.
pub fn collect(f: impl Fn() -> Vec<SavedWindow> + 'static) { file().before_save(move |d| d.windows = f()); LIVE.set(true); file().edit().clean = false; }
/// Leaves the saved windows as they are until `collect` is called again.
pub fn pause() { LIVE.set(false); file().stop_asking(); }
pub fn changed() { if LIVE.get() { file().changed() } }
pub fn save(clean: bool) { file().edit().clean = clean; file().flush(); }

//! Preferences.
use super::{jsonfile::JsonFile, paths};
use crate::events::{Event, fire};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, Ref};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub theme: String, pub accent: String,
    /// "list" or "grid"
    pub view: String,
    /// "name", "time", "kind" or "size"
    pub sort: String, pub down: bool,
    pub hidden: bool, pub endings: bool,
    /// Folders the person put in the side list.
    pub pins: Vec<String>,
    /// left, top, width, height, maximized
    pub window: Option<Vec<f64>>,
}
impl Default for Settings { fn default() -> Self { Self { theme: "system".into(), accent: "capella".into(), view: "list".into(), sort: "name".into(), down: false, hidden: false, endings: true, pins: vec![], window: None } } }

thread_local! { static FILE: Cell<Option<&'static JsonFile<Settings>>> = const { Cell::new(None) }; }
fn file() -> &'static JsonFile<Settings> { FILE.get().expect("settings are loaded first") }
/// The first time, it starts out looking like the person's Starzline Browser.
pub fn load(borrow_look: bool) {
    let f = paths::file("settings.json"); let first = !f.exists(); FILE.set(Some(JsonFile::open(f, 500)));
    if first && borrow_look && let Some(v) = browser_look() { change("theme", |s| (s.theme, s.accent) = v) }
}
fn browser_look() -> Option<(String, String)> {
    let f = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Starzline\settings.json"); let v: serde_json::Value = serde_json::from_slice(&std::fs::read(f).ok()?).ok()?; Some((v["theme"].as_str()?.into(), v["accent"].as_str()?.into()))
}
pub fn flush() { file().flush() }
/// Keep the borrow short: nothing can change a setting while it is held.
pub fn cur() -> Ref<'static, Settings> { file().get() }
pub fn change(what: &str, f: impl FnOnce(&mut Settings)) { f(&mut file().edit()); file().changed(); fire(Event::Setting(what.into())) }

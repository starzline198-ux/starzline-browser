//! User preferences. The JSON names are the ones the settings page and older profiles use.
use super::{Res, jsonfile::JsonFile, new_id, omnibox, paths};
use crate::events::{Event, fire};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use std::cell::{Cell, Ref, RefMut};

/// Older files can hold null where text is expected.
pub fn or_default<'d, D: Deserializer<'d>, T: Default + Deserialize<'d>>(d: D) -> Result<T, D::Error> { Ok(Option::<T>::deserialize(d)?.unwrap_or_default()) }

#[derive(Clone, Serialize, Deserialize)]
pub struct Shortcut {
    #[serde(default = "new_id")] pub id: String,
    #[serde(default, deserialize_with = "or_default")] pub title: String,
    #[serde(default, deserialize_with = "or_default")] pub url: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SettingsData {
    // appearance
    pub theme: String, pub accent: String, pub density: String, pub tab_style: String, /** The tabs are across the top or down the side, and the side shows names or only icons. */ pub tab_place: String, pub side_slim: bool, pub bookmark_bar: String, pub show_home: bool,
    /// The window frame picks up the colour of the site.
    pub site_tint: bool,
    /// The size sites are shown at, and the ones that have their own.
    pub page_zoom: f64, pub zoom: std::collections::BTreeMap<String, f64>,
    // new tab page
    pub background: String, pub background_dim: i32, pub show_clock: bool, pub show_recent: bool, pub show_bookmarks: bool, pub shortcuts: Vec<Shortcut>,
    // general
    pub startup: String, pub homepage: String, pub search_engine: String, pub custom_search_url: String, pub suggestions: bool,
    // performance
    pub suspend_enabled: bool, pub suspend_minutes: i32, pub freeze_enabled: bool, pub memory_mode: String, pub suspend_pinned: bool, pub never_suspend: Vec<String>,
    // privacy
    pub tracking: String, pub save_passwords: bool, pub autofill: bool, pub block_popups: bool, pub shield: bool, pub shield_off: Vec<String>, /** Sites where copying and right-clicking always work. */ pub copy_sites: Vec<String>,
    // downloads
    pub download_path: String, pub ask_download: bool,
    /// Only the keyboard shortcuts that differ from the defaults.
    pub keys: Map<String, Value>,
    /// Look for a new version of Starzline once a day.
    pub update_check: bool,
    // state
    pub welcome_done: bool,
    /// left, top, width, height, maximized
    pub window: Option<Vec<f64>>,
}

impl Default for SettingsData {
    fn default() -> Self {
        let s = |x: &str| x.to_string();
        let site = |t: &str, u: &str| Shortcut { id: new_id(), title: s(t), url: s(u) };
        Self {
            theme: s("system"), accent: s("capella"), density: s("comfortable"), tab_style: s("floating"), tab_place: s("top"), side_slim: false, bookmark_bar: s("newtab"), show_home: true, site_tint: true, page_zoom: 1.0, zoom: Default::default(),
            background: s("sky"), background_dim: 35, show_clock: true, show_recent: true, show_bookmarks: false,
            shortcuts: vec![site("YouTube", "https://www.youtube.com/"), site("Gmail", "https://mail.google.com/"), site("Maps", "https://www.google.com/maps"), site("Drive", "https://drive.google.com/"), site("Wikipedia", "https://www.wikipedia.org/")],
            startup: s("restore"), homepage: s(""), search_engine: s("google"), custom_search_url: s(""), suggestions: true,
            suspend_enabled: true, suspend_minutes: 5, freeze_enabled: true, memory_mode: s("balanced"), suspend_pinned: false, never_suspend: vec![],
            tracking: s("balanced"), save_passwords: true, autofill: true, block_popups: true, shield: true, shield_off: vec![], copy_sites: vec![],
            download_path: s(""), ask_download: false, keys: Map::new(),
            update_check: true, welcome_done: false, window: None,
        }
    }
}

thread_local! { static FILE: Cell<Option<&'static JsonFile<SettingsData>>> = const { Cell::new(None) }; }
fn file() -> &'static JsonFile<SettingsData> { FILE.get().expect("settings are loaded first") }

const CHOICES: &[(&str, &[&str])] = &[
    ("theme", &["system", "dark", "blue", "light"]),
    ("accent", &["capella", "arcturus", "antares", "spica", "rigel", "vega", "sirius"]),
    ("density", &["comfortable", "compact"]),
    ("tabStyle", &["floating", "attached"]),
    ("tabPlace", &["top", "side"]),
    ("bookmarkBar", &["always", "newtab", "never"]),
    ("background", &["sky", "plain", "dusk", "tide", "moss", "image"]),
    ("startup", &["restore", "newtab", "home"]),
    ("searchEngine", &["google", "bing", "duckduckgo", "brave", "ecosia", "custom"]),
    ("memoryMode", &["balanced", "maximum"]),
    ("tracking", &["off", "basic", "balanced", "strict"]),
];

pub fn load() { FILE.set(Some(JsonFile::open(paths::file("settings.json"), 800))); forget_orb() }
/// Version 1.0 had an assistant, and kept the keys people gave it. Nothing uses them now, so they don't stay on the PC.
fn forget_orb() { for p in ["openrouter", "nvidia", "gemini", "freellmapi", "ollama", "custom"] { let _ = std::fs::remove_file(paths::file(&format!("orb-{p}.key"))); } }
pub fn flush() { file().flush() }
/// Keep the borrow short: nothing can change a setting while it is held.
pub fn cur() -> Ref<'static, SettingsData> { file().get() }
/// For the few changes that don't come from the settings page. Follow with `touch`.
pub fn edit() -> RefMut<'static, SettingsData> { file().edit() }
pub fn touch(key: &str) { file().changed(); fire(Event::Setting(key.into())); }

pub fn to_json() -> Value {
    let mut v = serde_json::to_value(&*cur()).unwrap_or_default();
    if let Some(o) = v.as_object_mut() { o.remove("window"); o.remove("zoom"); }
    v
}

/// Sets one preference from untyped JSON. Refuses names and values that aren't acceptable.
pub fn set(key: &str, value: Value) -> Res<()> {
    let bad = || format!("Bad value for {key}");
    let mut all = serde_json::to_value(&*cur()).map_err(super::say)?;
    let o = all.as_object_mut().ok_or_else(bad)?;
    if key == "window" || key == "zoom" || !o.contains_key(key) { return Err(format!("Unknown setting {key}")) }
    if value.is_null() { return Err(bad()) }
    if let Some((_, allowed)) = CHOICES.iter().find(|c| c.0 == key) && !value.as_str().is_some_and(|v| allowed.contains(&v) || key == "background" && crate::engine::pages::has_wall(v)) { return Err(bad()) }
    o.insert(key.into(), value);
    let mut s: SettingsData = serde_json::from_value(all).map_err(|_| bad())?;
    s.suspend_minutes = s.suspend_minutes.clamp(1, 240);
    s.background_dim = s.background_dim.clamp(0, 80); s.page_zoom = s.page_zoom.clamp(0.25, 5.0);
    if key == "homepage" && !s.homepage.is_empty() { s.homepage = omnibox::resolve(&s.homepage, false).url }
    if key == "shortcuts" && s.shortcuts.iter().any(|x| !omnibox::is_web_url(&x.url)) { return Err("Shortcut needs a web address".into()) }
    *edit() = s; touch(key); Ok(())
}

pub const ENGINES: &[(&str, &str, &str)] = &[
    ("google", "Google", "https://www.google.com/search?q="),
    ("bing", "Bing", "https://www.bing.com/search?q="),
    ("duckduckgo", "DuckDuckGo", "https://duckduckgo.com/?q="),
    ("brave", "Brave Search", "https://search.brave.com/search?q="),
    ("ecosia", "Ecosia", "https://www.ecosia.org/search?q="),
];
pub fn engine_name() -> &'static str { ENGINES.iter().find(|e| e.0 == cur().search_engine).map_or("your search engine", |e| e.1) }
pub fn search_url(query: &str) -> String {
    let s = cur(); let q = encode(query).replace("%20", "+");
    if s.search_engine == "custom" && s.custom_search_url.contains("%s") && omnibox::is_web_url(&s.custom_search_url.replace("%s", "x")) { return s.custom_search_url.replace("%s", &q) }
    format!("{}{q}", ENGINES.iter().find(|e| e.0 == s.search_engine).unwrap_or(&ENGINES[0]).2)
}
/// Percent-encodes everything except letters, digits and -_.~
pub fn encode(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for b in s.bytes() { if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { o.push(b as char) } else { o += &format!("%{b:02X}") } }
    o
}

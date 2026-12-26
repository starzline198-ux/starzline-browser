//! Everything the keyboard can do, with the default shortcut for each. People can change them in Settings.
use super::settings;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub const ALL: &[(&str, &str, &str)] = &[
    ("newTab", "New tab", "Ctrl+T"), ("closeTab", "Close tab", "Ctrl+W"), ("reopenTab", "Reopen closed tab", "Ctrl+Shift+T"),
    ("newWindow", "New window", "Ctrl+N"), ("newPrivate", "New private window", "Ctrl+Shift+N"),
    ("nextTab", "Next tab", "Ctrl+Tab"), ("prevTab", "Previous tab", "Ctrl+Shift+Tab"), ("searchTabs", "Search open tabs", "Ctrl+Shift+A"),
    ("focusAddress", "Go to the address bar", "Ctrl+L"), ("reload", "Reload", "Ctrl+R"), ("hardReload", "Reload without cache", "Ctrl+Shift+R"),
    ("back", "Back", "Alt+Left"), ("forward", "Forward", "Alt+Right"), ("home", "Home", "Alt+Home"),
    ("bookmark", "Bookmark this page", "Ctrl+D"), ("bookmarks", "Bookmarks", "Ctrl+Shift+O"), ("bookmarkBar", "Show or hide the bookmarks bar", "Ctrl+Shift+B"),
    ("history", "History", "Ctrl+H"), ("downloads", "Downloads", "Ctrl+J"), ("memory", "Memory manager", "Shift+Escape"),
    ("suspendOthers", "Suspend all background tabs", "Ctrl+Shift+S"), ("assistant", "Open Orb, the assistant", "Ctrl+Shift+Space"),
    ("clearData", "Clear browsing data", "Ctrl+Shift+Delete"), ("fullscreen", "Full screen", "F11"),
    ("zoomIn", "Zoom in", "Ctrl+OemPlus"), ("zoomOut", "Zoom out", "Ctrl+OemMinus"), ("zoomReset", "Reset zoom", "Ctrl+0"),
];
/// Fixed extras that everyone's fingers already know.
const EXTRA: &[(&str, &str)] = &[
    ("F5", "reload"), ("Ctrl+F5", "hardReload"), ("Alt+D", "focusAddress"), ("F6", "focusAddress"), ("Ctrl+K", "focusAddress"), ("Ctrl+F4", "closeTab"),
    ("Ctrl+PageDown", "nextTab"), ("Ctrl+PageUp", "prevTab"), ("Escape", "stop"), ("Ctrl+Shift+W", "closeWindow"), ("Ctrl+9", "tabLast"),
    ("Ctrl+Add", "zoomIn"), ("Ctrl+Shift+OemPlus", "zoomIn"), ("Ctrl+Subtract", "zoomOut"), ("Ctrl+Shift+OemMinus", "zoomOut"),
];

pub fn keys_for(id: &str) -> String {
    if let Some(k) = settings::cur().keys.get(id).and_then(|k| k.as_str()) { return k.into() }
    ALL.iter().find(|c| c.0 == id).map(|c| c.2.to_string()).unwrap_or_default()
}
/// Which command uses these keys. Chosen shortcuts win over the fixed ones.
pub fn owner(keys: &str) -> Option<String> {
    if keys.is_empty() { return None }
    if let Some(c) = ALL.iter().rev().find(|c| keys_for(c.0) == keys) { return Some(c.0.into()) }
    if let Some(c) = EXTRA.iter().find(|c| c.0 == keys) { return Some(c.1.into()) }
    keys.strip_prefix("Ctrl+").filter(|n| n.len() == 1 && ("1"..="8").contains(n)).map(|n| format!("tab{n}"))
}

pub fn down(k: VIRTUAL_KEY) -> bool { unsafe { GetKeyState(k.0 as i32) < 0 } }
/// The names are the ones saved in people's settings, so they must not change.
fn name(k: u16) -> Option<String> {
    Some(match VIRTUAL_KEY(k) {
        _ if (0x30..=0x39).contains(&k) || (0x41..=0x5A).contains(&k) => (k as u8 as char).to_string(),
        _ if (0x60..=0x69).contains(&k) => (k - 0x60).to_string(),
        _ if (0x70..=0x87).contains(&k) => format!("F{}", k - 0x6F),
        VK_LEFT => "Left".into(), VK_RIGHT => "Right".into(), VK_UP => "Up".into(), VK_DOWN => "Down".into(), VK_HOME => "Home".into(), VK_END => "End".into(),
        VK_NEXT => "PageDown".into(), VK_PRIOR => "PageUp".into(), VK_TAB => "Tab".into(), VK_ESCAPE => "Escape".into(), VK_SPACE => "Space".into(), VK_RETURN => "Return".into(),
        VK_BACK => "Back".into(), VK_DELETE => "Delete".into(), VK_INSERT => "Insert".into(), VK_ADD => "Add".into(), VK_SUBTRACT => "Subtract".into(), VK_MULTIPLY => "Multiply".into(), VK_DIVIDE => "Divide".into(),
        VK_OEM_PLUS => "OemPlus".into(), VK_OEM_MINUS => "OemMinus".into(), VK_OEM_COMMA => "OemComma".into(), VK_OEM_PERIOD => "OemPeriod".into(),
        VK_OEM_1 => "Oem1".into(), VK_OEM_2 => "OemQuestion".into(), VK_OEM_3 => "Oem3".into(), VK_OEM_4 => "OemOpenBrackets".into(), VK_OEM_5 => "Oem5".into(), VK_OEM_6 => "Oem6".into(), VK_OEM_7 => "OemQuotes".into(),
        _ => return None,
    })
}
pub fn describe(key: u16) -> Option<String> {
    let n = name(key)?; let mut s = String::new();
    if down(VK_CONTROL) { s += "Ctrl+" } if down(VK_MENU) { s += "Alt+" } if down(VK_SHIFT) { s += "Shift+" }
    Some(s + &n)
}
/// The command for a key that was just pressed, given what else is held down.
pub fn matching(key: u16) -> Option<String> { owner(&describe(key)?) }

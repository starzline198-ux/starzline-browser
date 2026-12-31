//! The main menu, a tab's menu, and the small panels that open from the toolbar.
use super::gfx::{Align, font, layout, Rect};
use super::input::{self, Edit};
use super::menus::{self, Item, item, line};
use super::popup::{self, Kind, Place, Popup};
use super::surface::{El, Ui, act};
use super::window::Window;
use crate::core::{passwords, accounts, bookmarks, commands::keys_for, downloads::{self, Item as Download}, fileicon, omnibox, settings, shell, unlock};
use crate::engine::{com::{get, h, text}, env, shield, tab::{State, Tab}};
use crate::{app, ask, exec};
use std::collections::HashMap;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_DOWN, VK_END, VK_HOME, VK_NEXT, VK_PRIOR, VK_RETURN, VK_UP};
use windows::core::Interface;

pub fn permission_name(k: COREWEBVIEW2_PERMISSION_KIND) -> &'static str {
    match k { COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => "Microphone", COREWEBVIEW2_PERMISSION_KIND_CAMERA => "Camera", COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => "Location", COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => "Notifications", COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS => "Other sensors", COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => "Clipboard read", COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => "Multiple automatic downloads", COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE => "File read write", COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY => "Autoplay", COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS => "Local fonts", COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES => "Midi system exclusive messages", COREWEBVIEW2_PERMISSION_KIND_WINDOW_MANAGEMENT => "Window management", _ => "Unknown permission" }
}
/// Permissions someone has allowed or blocked: the site, what for, and whether it's allowed.
pub async fn permissions(p: &ICoreWebView2Profile) -> Vec<(String, COREWEBVIEW2_PERMISSION_KIND, bool)> {
    let Ok(p) = p.cast::<ICoreWebView2Profile4>() else { return vec![] }; let Ok(Some(l)) = ask!(GetNonDefaultPermissionSettingsCompletedHandler, |cb| p.GetNonDefaultPermissionSettings(&cb)) else { return vec![] };
    (0..get(|n| unsafe { l.Count(n) })).filter_map(|i| unsafe { l.GetValueAtIndex(i) }.ok()).map(|s| (text(|p| unsafe { s.PermissionOrigin(p) }), get(|p| unsafe { s.PermissionKind(p) }), get(|p| unsafe { s.PermissionState(p) }) == COREWEBVIEW2_PERMISSION_STATE_ALLOW)).collect()
}
pub async fn forget_permission(p: &ICoreWebView2Profile, origin: &str, kind: COREWEBVIEW2_PERMISSION_KIND) { if let Ok(p) = p.cast::<ICoreWebView2Profile4>() { let o = h(origin); let _ = ask!(done SetPermissionStateCompletedHandler, |cb| p.SetPermissionState(kind, &o, COREWEBVIEW2_PERMISSION_STATE_DEFAULT, &cb)); } }
/// Every cookie, or those one address would be sent.
pub async fn cookies(v: &ICoreWebView2, url: &str) -> Vec<ICoreWebView2Cookie> {
    let Ok(m) = v.cast::<ICoreWebView2_2>().and_then(|v| unsafe { v.CookieManager() }) else { return vec![] }; let u = h(url); let Ok(Some(l)) = ask!(GetCookiesCompletedHandler, |cb| m.GetCookies(&u, &cb)) else { return vec![] }; (0..get(|n| unsafe { l.Count(n) })).filter_map(|i| unsafe { l.GetValueAtIndex(i) }.ok()).collect()
}
pub fn delete_cookies(v: &ICoreWebView2, l: &[ICoreWebView2Cookie]) { if l.iter().any(|c| text(|p| unsafe { c.Domain(p) }).ends_with("google.com")) { accounts::clear() } if let Ok(m) = v.cast::<ICoreWebView2_2>().and_then(|v| unsafe { v.CookieManager() }) { for c in l { let _ = unsafe { m.DeleteCookie(c) }; } } }

pub fn download_status(d: &Download) -> String {
    match d.state.as_str() { "done" => return shell::size(d.total as f64) + if d.unsure { ", safety not confirmed" } else { "" }, "cancelled" => return "Cancelled".into(), "failed" => return d.error.clone().filter(|e| !e.is_empty()).unwrap_or_else(|| "Didn't finish".into()), _ => {} }
    if d.checking() { return format!("{}, finishing", shell::size(d.total as f64)) }
    let mut s = shell::size(d.received as f64); if d.total > 0 { s += &format!(" of {}", shell::size(d.total as f64)) } if d.state == "paused" { return s + ", paused" } if d.speed <= 0.0 { return s }
    let left = if d.total > 0 { (d.total - d.received) as f64 / d.speed } else { 0.0 }; s += &format!(" at {}/s", shell::size(d.speed)); if left < 1.0 { s } else if left >= 3600.0 { s + &format!(", {} h left", (left / 3600.0) as i64) } else if left > 60.0 { s + &format!(", {} min left", (left / 60.0) as i64) } else { s + &format!(", {} s left", left as i64) }
}

/// The same in fewer words, for the small panel: "2.3/3.8 MB \u{2022} 2 s left".
fn brief(d: &Download) -> String {
    if d.checking() { return download_status(d) }
    let (got, all) = (shell::size(d.received as f64), shell::size(d.total as f64)); let unit = |s: &str| s.rsplit(' ').next().unwrap_or("").to_string(); let s = if d.total <= 0 { got } else if unit(&got) == unit(&all) { format!("{}/{all}", got.split(' ').next().unwrap_or("")) } else { format!("{got} of {all}") };
    if d.state == "paused" { return s + " \u{2022} Paused" } if d.speed <= 0.0 || d.total <= 0 { return s } let left = (d.total - d.received).max(0) as f64 / d.speed; s + &if left >= 3600.0 { format!(" \u{2022} {} h left", (left / 3600.0) as i64) } else if left > 60.0 { format!(" \u{2022} {} min left", (left / 60.0) as i64) } else { format!(" \u{2022} {} s left", (left as i64).max(1)) }
}

thread_local! { static OFFER: RefCell<Weak<Popup>> = const { RefCell::new(Weak::new()) }; }
/// Takes away the saved sign-ins, if they're showing.
pub fn drop_offer() { if let Some(p) = OFFER.take().upgrade() && p.is_open() { p.close() } }
/// How much of the downloads list shows before it scrolls.
const LIST: f32 = 330.0;
impl Window {
    pub fn panel(self: &Rc<Self>, from: &str, place: Place, draw: impl Fn(&mut Ui, &Rc<Window>) + 'static) -> Option<Rc<Popup>> {
        popup::close_all(); let at = self.surface().el(from).map(|e| e.rect).unwrap_or(self.address.rect()); let me = Rc::downgrade(self); Popup::open(self.hwnd(), self.private, Kind::Panel, place, self.surface().to_screen(at), (self.hwnd(), from), move |ui| if let Some(w) = me.upgrade() { draw(ui, &w) })
    }
    /// Menus need the keyboard, so it's borrowed from the page and given back afterwards.
    pub fn borrow_keys(self: &Rc<Self>, p: Option<Rc<Popup>>) { if let Some(p) = p { let was = self.web_focus.get(); self.take_focus(); let me = Rc::downgrade(self); p.on_closed(move || if was && let Some(w) = me.upgrade() && !w.address.focused() { exec::post(move || if input::focused().is_none() { w.focus_page() }) }) } }

    pub fn show_main_menu(self: &Rc<Self>) {
        let c = |t: &str, icon: &'static str, id: &'static str| { let w = self.clone(); item(icon, t, &keys_for(id), move || w.run(id)) }; let page = |t: &str, icon: &'static str, p: &'static str| { let w = self.clone(); item(icon, t, "", move || w.open_internal(p)) }; let (w1, w2, w3) = (self.clone(), self.clone(), self.clone()); let web = self.active().is_some_and(|t| omnibox::is_web_url(&t.address()));
        let recent: Vec<Item> = self.recently_closed(10).into_iter().enumerate().map(|(i, g)| {
            let w = self.clone(); let l = &g.what.tabs; let front = l.get(g.what.active.max(0) as usize).or(l.first()); let name = front.map_or_else(String::new, |t| if t.title.is_empty() { omnibox::display(&t.url) } else { t.title.clone() }); let (many, id) = (l.len() > 1, g.id);
            item(if many { "app-window" } else { "" }, if many { format!("{} tabs: {name}", l.len()) } else { name }, &if i == 0 { keys_for("reopenTab") } else { String::new() }, move || w.bring_back(Some(id)))
        }).collect(); let none = recent.is_empty();
        let w = self.clone(); let zoom = Item { text: "Zoom".into(), icon: "zoom-in", custom: Some(Rc::new(move |ui, r| {
            let now = w.zoom(); let p = ui.p; ui.line("Zoom", Rect::new(r.x, r.y, 90.0, r.h), font(13.0), p.text); let mut x = r.right() - 148.0; let mut b = |ui: &mut Ui, w2: f32, icon, name: &'static str, f: Rc<dyn Fn()>| { ui.icon_button(Rect::new(x, r.y + 3.0, w2, 26.0), icon, 14.0, p.text, act(name, name, move || f())); x += w2; };
            let z = |c: &'static str| { let w = w.clone(); Rc::new(move || w.run(c)) as Rc<dyn Fn()> }; b(ui, 30.0, "minus", "Zoom out", z("zoomOut")); let at = r.right() - 118.0; b(ui, 44.0, "", "Reset zoom", z("zoomReset")); ui.line_mid(&format!("{}%", (now * 100.0).round()), Rect::new(at, r.y, 44.0, r.h), font(13.0), p.text); b(ui, 30.0, "plus", "Zoom in", z("zoomIn"));
            let full = w.clone(); b(ui, 34.0, "maximize", "Full screen", Rc::new(move || { popup::close_all(); full.run("fullscreen") }));
        })), ..Default::default() };
        let items = vec![c("New tab", "plus", "newTab"), c("New window", "app-window", "newWindow"), c("New private window", "eye-off", "newPrivate"), line(), c("History", "clock", "history"), Item { text: "Recently closed".into(), icon: "history", sub: recent, off: none, ..Default::default() }, c("Bookmarks", "bookmark", "bookmarks"), c("Downloads", "download", "downloads"), page("Extensions", "puzzle", "extensions"), line(),
            c(if self.active().is_some_and(|t| t.mate().is_some()) { "End split view" } else { "Split view" }, "columns-2", "split"), c("Memory manager", "gauge", "memory"), c("Suspend background tabs", "moon", "suspendOthers"), line(), zoom, item("search", "Find on page", "Ctrl+F", move || w1.find_on_page()), item("smartphone", "Send to your phone", "", move || if let Some(t) = w3.active() { w3.show_phone(&t.address()) }).off_if(!web), item("printer", "Print", "Ctrl+P", move || if let Some(v) = w2.active().and_then(|t| t.core()).and_then(|v| v.cast::<ICoreWebView2_16>().ok()) { let _ = unsafe { v.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER) }; }), line(), page("Settings", "settings", "settings"), item("x", "Exit", "", app::quit)];
        let Some(e) = self.surface().el("menu") else { return }; popup::close_all(); let p = menus::show(self.hwnd(), self.private, Place::Right, self.surface().to_screen(e.rect), (self.hwnd(), "menu"), items); self.borrow_keys(p)
    }
    pub fn zoom(&self) -> f64 { self.active().map_or(1.0, |t| crate::core::zoom::of(&t.address(), t.private)) }
    fn find_on_page(self: &Rc<Self>) {
        let Some(v) = self.active().and_then(|t| t.core()) else { return }; self.focus_page(); let go = || -> windows::core::Result<()> { unsafe { let e = v.cast::<ICoreWebView2_2>()?.Environment()?.cast::<ICoreWebView2Environment15>()?; let o = e.CreateFindOptions()?; o.SetFindTerm(&h(""))?; v.cast::<ICoreWebView2_28>()?.Find()?.Start(&o, None) } }; if let Err(e) = go() { crate::core::paths::log(format!("Find: {e}")) }
    }

    pub fn tab_menu(self: &Rc<Self>, t: &Rc<Tab>) -> Vec<Item> {
        let all = self.tabs.borrow().clone(); let i = all.iter().position(|x| x.id == t.id).unwrap_or(0); let url = t.address(); let web = omnibox::is_web_url(&url); let host = omnibox::host_of(&url); let kept = settings::cur().never_suspend.contains(&host); let (pinned, muted) = (t.pinned.get(), t.muted.get());
        let d = |icon, text: &str, keys: &str, f: fn(&Rc<Window>, &Rc<Tab>)| { let (w, t) = (self.clone(), t.clone()); item(icon, text, keys, move || f(&w, &t)) }; let many = |text: &str, l: Vec<Rc<Tab>>| { let w = self.clone(); let none = l.is_empty(); item("", text, "", move || for t in &l { if !t.pinned.get() { w.close_tab(t, false) } }).off_if(none) };
        let w = self.clone(); let mut l = vec![item("plus", "New tab", "", { let t = t.clone(); move || { let g = t.group.borrow().clone(); w.open_at("starzline://newtab/", i + 1, g.as_ref()); w.address.focus_all() } }), d("rotate-cw", "Reload", "", |_, t| t.reload(false)), d("app-window", "Move to new window", "", |w, t| w.move_out(t)).off_if(all.len() < 2), d("copy", "Duplicate", "", |w, t| { let mut s = t.save(); s.pinned = false; let i = w.index(t); w.open_saved(&s, Some(i + 1), true); }),
            d(if pinned { "pin-off" } else { "pin" }, if pinned { "Unpin" } else { "Pin" }, "", |w, t| w.toggle_pin(t)), d(if muted { "volume-2" } else { "volume-x" }, if muted { "Unmute" } else { "Mute" }, "", |w, t| w.toggle_mute(t))];
        l.extend(self.group_items(t));
        if t.mate().is_some() { l.extend([d("columns-2", "Swap sides", "", |w, t| w.swap_split(t)), d("", "End split view", "", |w, t| w.unsplit(t))]) } else if t.is_active() { l.push(d("columns-2", "Split view with a new tab", &keys_for("split"), |w, _| w.toggle_split())) } else { l.push(d("columns-2", "Show beside the open tab", "", |w, t| if let Some(a) = w.active() { w.split(&a, t) })) }
        l.extend([line(), d("moon", "Suspend tab", "", |w, t| w.suspend_tab(t)).off_if(!t.awake())]);
        if web && !self.private { let w = self.clone(); l.push(item(if kept { "moon" } else { "sun" }, if kept { "Let this site be suspended" } else { "Never suspend this site" }, "", move || { { let mut s = settings::edit(); if kept { s.never_suspend.retain(|x| *x != host) } else { s.never_suspend.push(host.clone()) } } settings::touch("neverSuspend"); w.toast(&if kept { format!("{host} can be suspended again.") } else { format!("{host} will stay awake in the background.") }) })) }
        if web { let free = unlock::on(&url, self.private); l.push(item("mouse-pointer-click", if free { "Let this site control copying" } else { "Always allow copy and right-click" }, "", { let (w, t) = (self.clone(), t.clone()); move || w.free_copying(&t, !free) })) }
        l.extend([line(), d("x", "Close", &keys_for("closeTab"), |w, t| w.close_tab(t, false)), many("Close other tabs", all.iter().filter(|x| x.id != t.id).cloned().collect()), many(if settings::cur().tab_place == "side" { "Close tabs below" } else { "Close tabs to the right" }, all[(i + 1).min(all.len())..].to_vec()), { let last = self.recently_closed(1); d("", if last.iter().any(|g| g.at.is_none() && g.what.tabs.len() > 1) { "Reopen closed window" } else if last.iter().any(|g| g.what.tabs.len() > 1) { "Reopen closed group" } else { "Reopen closed tab" }, &keys_for("reopenTab"), |w, _| w.run("reopenTab")).off_if(last.is_empty()) }]);
        let top = settings::cur().tab_place != "side"; l.extend([line(), item("panel-left", if top { "Show tabs down the side" } else { "Show tabs across the top" }, "", move || { let _ = settings::set("tabPlace", if top { "side" } else { "top" }.into()); })]); l
    }

    /// Lets a site stop people from copying and right-clicking, or not.
    fn free_copying(self: &Rc<Self>, t: &Rc<Tab>, on: bool) { let u = t.address(); unlock::set(&u, self.private, on); let h = omnibox::short_host(&omnibox::host_of(&u)); self.toast(&if on { format!("Copying and right-clicking now always work on {h}.") } else { format!("{h} decides about copying and right-clicking again.") }) }

    // ---------- tab search ----------
    pub fn show_tab_search(self: &Rc<Self>) {
        let me: Rc<RefCell<Option<Rc<Edit>>>> = Default::default(); let scroll = Rc::new(Cell::new(0f32)); let found = |w: &Window, q: &str| { let q = q.trim().to_lowercase(); let mut l: Vec<_> = w.tabs.borrow().iter().filter(|t| format!("{} {}", t.display_title(), t.address()).to_lowercase().contains(&q)).cloned().collect(); l.sort_by_key(|t| std::cmp::Reverse(t.last_active.get())); l }; let (b, s) = (me.clone(), scroll.clone());
        let Some(p) = self.panel("search", if self.side().is_some() { Place::Left } else { Place::Right }, move |ui, w| {
            let Some(b) = b.borrow().clone() else { return ui.want(376.0, 100.0) }; let wide = 376.0; let list = found(w, &b.text()); let full = list.len() as f32 * 46.0; let show = full.clamp(38.0, 420.0); ui.want(wide, show + 60.0); s.set(s.get().clamp(0.0, (full - show).max(0.0))); let p = ui.p; input::boxed(ui, &b, "searchbox", "Search open tabs", Rect::new(10.0, 10.0, wide - 20.0, 34.0));
            if list.is_empty() { ui.para("No open tabs match that.", 18.0, 56.0, wide - 36.0, font(12.5), p.text2); } let area = Rect::new(8.0, 52.0, wide - 16.0, show); ui.clip(area); let mut y = 52.0 - s.get();
            for t in list {
                let r = Rect::new(8.0, y, wide - 16.0, 46.0); y += 46.0; if r.bottom() < area.y || r.y > area.bottom() { continue } let (w1, t1) = (w.clone(), t.clone()); ui.row(r, false, El { focusable: true, ..act(format!("t{}", t.id), t.display_title(), move || { popup::close_all(); w1.activate(&t1); w1.focus_page() }) });
                let ir = Rect::new(r.x + 10.0, r.y, 16.0, r.h); match &*t.icon.borrow() { Some(i) => ui.site_icon(i, ir.center(16.0, 16.0), 1.0), None => ui.pen.icon("globe", ir, 15.0, p.text2) } let tw = r.w - 37.0 - 40.0; ui.line(&t.display_title(), Rect::new(r.x + 37.0, r.y + 5.0, tw, 19.0), font(13.0), p.text); let under = if t.state.get() == State::Suspended { "Suspended".into() } else if t.is_internal() { "Starzline".into() } else { omnibox::host_of(&t.address()) }; ui.line(&under, Rect::new(r.x + 37.0, r.y + 23.0, tw, 17.0), font(11.5), p.text2);
                let (w1, t1) = (w.clone(), t.clone()); ui.icon_button(Rect::new(r.right() - 32.0, r.y + 11.0, 24.0, 24.0), "x", 13.0, p.text, act(format!("x{}", t.id), "Close tab", move || { w1.close_tab(&t1, false); popup::redraw_all() }));
            } ui.unclip();
        }) else { return };
        let Some(e) = Edit::new(p.surface.hwnd(), "Search open tabs", 13.0, false) else { return }; let q = Rc::downgrade(&p); let s2 = scroll.clone(); *e.on_change.borrow_mut() = Some(Rc::new(move || { s2.set(0.0); if let Some(p) = q.upgrade() { p.redraw() } })); let (w, b) = (self.clone(), Rc::downgrade(&e));
        *e.on_key.borrow_mut() = Some(Rc::new(move |k| { if k != VK_RETURN.0 { return false } let first = b.upgrade().and_then(|b| found(&w, &b.text()).into_iter().next()); if let Some(t) = first { popup::close_all(); w.activate(&t); w.focus_page() } true }));
        let q = Rc::downgrade(&p); *p.surface.wheel.borrow_mut() = Some(Rc::new(move |_, d| { scroll.set(scroll.get() - d * 70.0); if let Some(p) = q.upgrade() { p.redraw() } })); *me.borrow_mut() = Some(e.clone()); let clear = me.clone(); p.on_closed(move || { clear.borrow_mut().take(); }); p.show(); e.focus();
    }

    // ---------- site information ----------
    pub fn show_site_info(self: &Rc<Self>) {
        let Some(t) = self.active() else { return }; let url = t.address(); let Some(v) = t.core().filter(|_| omnibox::is_web_url(&url)) else { return }; let host = omnibox::host_of(&url); let bad = crate::engine::tab::bad_certificate(&host); let secure = url.starts_with("https:") && !bad; type Row = (&'static str, String, &'static str, Rc<dyn Fn()>); let rows: Rc<RefCell<Vec<Row>>> = Default::default();
        if !self.private {
            let (on, off) = { let s = settings::cur(); (s.shield, s.shield_off.contains(&host)) }; let (t1, h1) = (t.clone(), host.clone());
            rows.borrow_mut().push(("shield", format!("Shield: {}", if !on { "off everywhere" } else if off { "off for this site" } else if !shield::working() { "couldn't start" } else { "blocking ads and trackers" }), if !on { "" } else if off { "Turn on" } else { "Turn off" }, Rc::new(move || { popup::close_all(); { let mut s = settings::edit(); if off { s.shield_off.retain(|x| *x != h1) } else { s.shield_off.push(h1.clone()) } } settings::touch("shieldOff"); let t = t1.clone(); exec::after(900, move || t.reload(false)); })))
        }
        { let free = unlock::on(&url, self.private); let (w1, t1) = (self.clone(), t.clone()); rows.borrow_mut().push(("mouse-pointer-click", if free { "Copy and right-click: always".into() } else { "Copy and right-click: site decides".into() }, if free { "Undo" } else { "Always allow" }, Rc::new(move || { popup::close_all(); w1.free_copying(&t1, !free) }))) }
        let (r, name) = (rows.clone(), omnibox::short_host(&host)); let Some(p) = self.panel("site", Place::Left, move |ui, _| {
            let wide = 346.0; let p = ui.p; ui.line(&name, Rect::new(16.0, 14.0, wide - 32.0, 20.0), font(14.0).bold(), p.text); ui.note(&name, Rect::new(16.0, 14.0, wide - 32.0, 20.0)); let mut y = 44.0; ui.pen.icon(if secure { "lock" } else { "triangle-alert" }, Rect::new(16.0, y, 16.0, 18.0), 16.0, if secure { p.accent_text } else { p.danger });
            y += ui.para(if secure { "Connection is secure" } else if bad { "Certificate problem" } else { "Connection is not secure" }, 42.0, y, wide - 58.0, font(13.0), p.text) + 2.0; y += ui.para(if secure { "What you send to this site is encrypted on the way." } else if bad { "This site couldn't prove who it is. Don't enter passwords or card numbers." } else { "Others on the network could read what you send. Don't enter passwords or card numbers." }, 42.0, y, wide - 58.0, font(12.0), p.text2) + 12.0;
            for (n, (icon, text, action, f)) in r.borrow().iter().enumerate() { let mut end = wide - 16.0; if !action.is_empty() { let bw = super::surface::button_width(action, false); end -= bw + 8.0; let f = f.clone(); ui.text_button(wide - 12.0 - bw, y + 5.0, 26.0, false, act(format!("row{n}"), *action, move || f())); } ui.pen.icon(icon, Rect::new(16.0, y, 16.0, 36.0), 16.0, p.text2); ui.line(text, Rect::new(42.0, y, end - 42.0, 36.0), font(13.0), p.text); ui.note(text, Rect::new(42.0, y, end - 42.0, 36.0)); y += 38.0 } ui.want(wide, y + 10.0)
        }) else { return }; p.show(); self.borrow_keys(Some(p.clone())); let w = self.clone();
        exec::spawn(async move {
            let Ok(prof) = env::profile(&v) else { return };
            for (origin, kind, ok) in permissions(&prof).await { if omnibox::host_of(&origin) != host { continue } let (p1, t1) = (prof.clone(), t.clone()); rows.borrow_mut().push(("sliders-horizontal", format!("{}: {}", permission_name(kind), if ok { "allowed" } else { "blocked" }), "Reset", Rc::new(move || { popup::close_all(); let (p, o, t) = (p1.clone(), origin.clone(), t1.clone()); exec::spawn(async move { forget_permission(&p, &o, kind).await; t.reload(false) }) }))) }
            let l = cookies(&v, &t.address()).await; let n = l.len(); rows.borrow_mut().push(("cookie", if n == 1 { "1 cookie".into() } else { format!("{n} cookies") }, if n > 0 { "Clear" } else { "" }, Rc::new(move || { popup::close_all(); delete_cookies(&v, &l); t.reload(false); w.toast(&format!("Cleared cookies for {host}. You may need to sign in again.")) }))); p.redraw()
        });
    }

    // ---------- bookmark editor ----------
    pub fn show_bookmark_editor(self: &Rc<Self>) {
        let Some(t) = self.active() else { return }; let url = t.address(); if !omnibox::is_web_url(&url) { return self.toast("Only web pages can be bookmarked.") } let old = bookmarks::by_url(&url); let fresh = old.is_none(); let b = match old { Some(b) => b, None => match bookmarks::add(&t.display_title(), Some(&url), "bar") { Ok(b) => b, Err(e) => return self.toast(&e) } }; let me: Rc<RefCell<Option<Rc<Edit>>>> = Default::default(); let (e1, id) = (me.clone(), b.id.clone()); let own: Rc<RefCell<std::rc::Weak<Popup>>> = Default::default(); let own1 = own.clone();
        let Some(p) = self.panel("address", Place::Right, move |ui, w| {
            let wide = 336.0; let p = ui.p; ui.want(wide, 228.0); let Some(e) = e1.borrow().clone() else { return }; let title = if fresh { "Bookmark added" } else { "Edit bookmark" }; ui.line(title, Rect::new(18.0, 14.0, 300.0, 22.0), font(14.0).bold(), p.text); ui.note(title, Rect::new(18.0, 14.0, 300.0, 22.0));
            ui.para("Name", 18.0, 46.0, 200.0, font(12.5), p.text2); input::boxed(ui, &e, "name", "Bookmark name", Rect::new(18.0, 67.0, wide - 36.0, 33.0)); ui.para("Folder", 18.0, 112.0, 200.0, font(12.5), p.text2); let now = bookmarks::root().parent_of(&id).map(|f| f.title.clone()).unwrap_or_default();
            let (id1, own2, w1) = (id.clone(), own1.clone(), w.clone()); let fr = Rect::new(18.0, 133.0, wide - 36.0, 32.0); ui.wide_button(fr, false, true, El { opens: true, ..act("folder", now, move || {
                let Some(p) = own2.borrow().upgrade() else { return }; let l: Vec<Item> = bookmarks::root().folders().into_iter().map(|f| { let (id, to, own) = (id1.clone(), f.id.clone(), own2.clone()); item("folder", f.title.clone(), "", move || { bookmarks::move_to(&id, &to, -1); if let Some(p) = own.borrow().upgrade() { p.redraw() } }) }).collect(); p.holds.set(true); let m = menus::show(w1.hwnd(), w1.private, Place::Left, p.surface.to_screen(fr), (p.surface.hwnd(), "folder"), l); if let Some(m) = m { m.on_closed(move || p.holds.set(false)) } }) }); ui.pen.icon("chevron-down", Rect::new(fr.right() - 28.0, fr.y, 16.0, fr.h), 13.0, p.text2);
            let x = wide - 18.0 - super::surface::button_width("Done", true); ui.text_button(x, 182.0, 30.0, true, act("done", "Done", popup::close_all)); let id2 = id.clone(); let rx = x - 8.0 - super::surface::button_width("Remove", false); ui.text_button(rx, 182.0, 30.0, false, act("remove", "Remove", move || { bookmarks::remove(&id2); popup::close_all() }));
        }) else { return };
        *own.borrow_mut() = Rc::downgrade(&p); let Some(e) = Edit::new(p.surface.hwnd(), "Bookmark name", 13.0, false) else { return }; e.set(&b.title); let q = Rc::downgrade(&p); *e.on_focus.borrow_mut() = Some(Rc::new(move |_| if let Some(p) = q.upgrade() { p.redraw() })); *e.on_key.borrow_mut() = Some(Rc::new(|k| { if k == VK_RETURN.0 { popup::close_all() } k == VK_RETURN.0 })); *me.borrow_mut() = Some(e.clone()); let typed = Rc::new(RefCell::new(b.title.clone()));
        let (t1, e1) = (typed.clone(), Rc::downgrade(&e)); *e.on_change.borrow_mut() = Some(Rc::new(move || if let Some(e) = e1.upgrade() { *t1.borrow_mut() = e.text() })); p.on_closed(move || { me.borrow_mut().take(); let name = typed.borrow().trim().to_string(); if !name.is_empty() && name != b.title && bookmarks::root().find(&b.id).is_some() { let _ = bookmarks::edit(&b.id, Some(&name), None); } }); p.show(); e.focus(); e.select_all();
    }

    // ---------- saved sign-ins ----------
    // the offer belongs to one page, and goes when the page does
    /// Opening it by itself mustn't get in the way of anything.
    pub fn may_offer(&self) -> bool { !self.minimized() && !self.full() && !self.address.focused() && !popup::busy() }
    pub fn show_signins(self: &Rc<Self>, asked: bool) {
        let Some(t) = self.active() else { return }; let url = t.source(); let l = passwords::users(&url); if l.is_empty() { return } let host = omnibox::host_of(&url);
        let Some(p) = self.panel("signins", Place::Right, move |ui, w| {
            let wide = 316.0; let p = ui.p; ui.line("Sign in as", Rect::new(16.0, 13.0, wide - 32.0, 20.0), font(14.0).bold(), p.text); ui.note("Sign in as", Rect::new(16.0, 13.0, wide - 32.0, 20.0)); let mut y = 42.0;
            for user in l.iter().take(10) {
                let r = Rect::new(8.0, y, wide - 16.0, 42.0); y += 44.0; let title = if user.is_empty() { "No name saved" } else { user }; let (t, u, w) = (t.clone(), user.clone(), w.clone());
                ui.row(r, false, El { hand: true, focusable: true, tip: format!("Fill in the name and password for {host}"), ..act(format!("in{user}"), format!("Sign in as {title}"), move || { popup::close_all(); t.sign_in(u.clone()); w.focus_page() }) });
                ui.pen.icon("key-round", Rect::new(r.x + 8.0, r.y, 18.0, r.h), 16.0, p.accent_text); ui.line(title, Rect::new(r.x + 38.0, r.y + 4.0, r.w - 48.0, 18.0), font(13.0), p.text); ui.line(&host, Rect::new(r.x + 38.0, r.y + 21.0, r.w - 48.0, 17.0), font(12.0), p.text2);
            }
            ui.want(wide, y + 6.0)
        }) else { return }; OFFER.set(Rc::downgrade(&p)); p.show(); if asked { self.borrow_keys(Some(p)) }
    }

    // ---------- Google accounts ----------
    pub fn show_accounts(self: &Rc<Self>) {
        if self.minimized() || self.full() { return } let signed = Rc::new(Cell::new(false)); let s1 = signed.clone();
        let Some(p) = self.panel("Google accounts", Place::Right, move |ui, w| {
            let wide = 330.0; let p = ui.p; let all = accounts::all(); let go = |url: String| { let w = w.clone(); move || { popup::close_all(); w.open_tab(Some(&url), true, None); } };
            ui.line("Google accounts", Rect::new(16.0, 14.0, 260.0, 20.0), font(14.0).bold(), p.text); ui.note("Google accounts", Rect::new(16.0, 14.0, 260.0, 20.0)); let mut y = 42.0;
            // a long list sits closer together, so all of it fits on a laptop screen
            let (high, face) = if all.len() > 4 { (44.0, 28.0) } else { (54.0, 34.0) }; let mid = high / 2.0;
            for a in &all {
                let r = Rect::new(8.0, y, wide - 16.0, high); y += high + 2.0; let title = if a.name.is_empty() { &a.email } else { &a.name };
                ui.row(Rect { w: r.w - 38.0, ..r }, false, El { tip: format!("Open Google as {}", a.email), hand: true, focusable: true, ..act(format!("as{}", a.email), format!("{title}, {}", a.email), go(accounts::address("https://www.google.com/", &a.email))) });
                ui.avatar(a, Rect::new(r.x + 25.0 - face / 2.0, r.y + mid - face / 2.0, face, face)); let t = Rect::new(r.x + 54.0, r.y + mid - if a.name.is_empty() { 10.0 } else { 19.0 }, r.w - 98.0, 20.0); ui.line(title, t, font(13.0), p.text); if !a.name.is_empty() { ui.line(&a.email, Rect { y: r.y + mid, h: 18.0, ..t }, font(12.0), p.text2); }
                ui.icon_button(Rect::new(r.right() - 34.0, r.y + mid - 16.0, 32.0, 32.0), "mail", 16.0, p.text, El { tip: "Open Gmail".into(), ..act(format!("mail{}", a.email), format!("Open Gmail as {}", a.email), go(accounts::address("https://mail.google.com/mail/", &a.email))) });
            }
            if all.is_empty() {
                y += ui.para(if signed.get() { "You're signed in to Google. Open Google once and your account will show up here." } else { "Sign in once, and Gmail, YouTube and the rest of Google will know you. Your accounts will be listed here." }, 16.0, y, wide - 32.0, font(12.5).line(19.0), p.text2) + 14.0;
                y += 32.0; let b = if signed.get() { act("open", "Open Google", go("https://www.google.com/".into())) } else { act("in", "Sign in to Google", go("https://accounts.google.com/ServiceLogin?continue=https%3A%2F%2Fwww.google.com%2F".into())) }; ui.text_button(16.0, y - 32.0, 32.0, true, b); y += 14.0;
            } else {
                ui.pen.fill(Rect::new(16.0, y + 5.0, wide - 32.0, 1.0), 0.0, p.line); y += 11.0;
                for (icon, name, url) in [("user-plus", "Add another account", "https://accounts.google.com/AddSession?continue=https%3A%2F%2Fwww.google.com%2F"), ("settings", "Manage your Google account", "https://myaccount.google.com/"), ("log-out", "Sign out of all accounts", "https://accounts.google.com/Logout?continue=https%3A%2F%2Fwww.google.com%2F")] {
                    let r = Rect::new(8.0, y, wide - 16.0, 34.0); y += 34.0; ui.row(r, false, El { hand: true, focusable: true, ..act(name, name, go(url.into())) }); ui.pen.icon(icon, Rect::new(r.x + 16.0, r.y, 17.0, r.h), 16.0, p.text2); ui.line(name, Rect::new(r.x + 54.0, r.y, r.w - 60.0, r.h), font(13.0), p.text);
                }
                y += 8.0;
            }
            if all.len() < 7 { y += ui.para("This list stays on this PC. Chrome keeps its own bookmarks and passwords, but you can bring them over in Settings.", 16.0, y, wide - 32.0, font(11.5).line(17.0), p.text2) + 6.0 } ui.want(wide, y + 8.0)
        }) else { return }; p.show(); self.borrow_keys(Some(p.clone()));
        // signed out some other way: the list mustn't outlast the sign-in
        let Some(v) = self.active().and_then(|t| t.core()) else { return };
        exec::spawn(async move { let on = cookies(&v, "https://accounts.google.com/").await.iter().any(|c| ["SID", "__Secure-1PSID"].contains(&text(|p| unsafe { c.Name(p) }).as_str())); s1.set(on); if !on { accounts::clear() } p.redraw() });
    }

    // ---------- downloads ----------
    pub fn show_downloads(self: &Rc<Self>) {
        if self.minimized() || self.full() { return } let there: RefCell<HashMap<String, bool>> = Default::default(); let began = std::time::Instant::now(); let placed: RefCell<(Vec<String>, std::time::Instant)> = RefCell::new((vec![], began));
        // how far down the list is, how much of it shows, and how long it is
        let scroll = Rc::new(Cell::new(0f32)); let span = Rc::new(Cell::new((0f32, 0f32))); let (sc, sp) = (scroll.clone(), span.clone()); let tall: RefCell<HashMap<String, f32>> = Default::default();
        let Some(p) = self.panel("downloads", Place::Right, move |ui, w| {
            let wide = 330.0; let p = ui.p; let head = Rect::new(20.0, 14.0, 250.0, 28.0); ui.line("Recent download history", head, font(15.5).bold(), p.text); ui.note("Recent download history", head); ui.icon_button(Rect::new(wide - 46.0, 13.0, 30.0, 30.0), "x", 17.0, p.text, El { tip: "Close".into(), ..act("shut", "Close downloads", popup::close_all) });
            let mut y = 52.0; let some: Vec<_> = downloads::all().into_iter().filter(|d| d.private == w.private).take(300).collect(); if some.is_empty() { y += ui.para("Files you download will show up here.", 20.0, y, wide - 40.0, font(13.0), p.text2) + 14.0 }
            let since = { let ids: Vec<_> = some.iter().map(|d| format!("{} {}", d.id, d.state)).collect(); let mut l = placed.borrow_mut(); if l.0 != ids { *l = (ids, std::time::Instant::now()) } Some(l.1) }; // rows that have just moved can't be pressed by mistake
            let height = |d: &Download| { let run = d.running(); let k = format!("{}{run}", d.id); if let Some(h) = tall.borrow().get(&k) { return *h } let h = if run { 62.0 } else { layout(&d.name(), font(13.5).bold().line(20.0), wide - 78.0, true, Align::Left).size().1.min(40.0) + 32.0 }; tall.borrow_mut().insert(k, h); h };
            let full: f32 = some.iter().map(height).sum(); let show = full.min(LIST); sc.set(sc.get().clamp(0.0, full - show)); sp.set((show, full)); let view = Rect::new(0.0, y, wide, show); let end = y + show; let at = ui.glide("scrolled", sc.get(), 170.0); y -= at; if show > 0.0 { ui.clip(view) }
            for d in some {
                let h = height(&d); if y + h <= view.y || y >= view.bottom() { y += h; continue }
                let (id, run, done, name) = (&d.id, d.running(), d.state == "done", d.name()); let here = !done || *there.borrow_mut().entry(id.clone()).or_insert_with(|| std::path::Path::new(&d.path).exists());
                // the row stays lit while the pointer is on its buttons, so nothing flickers on the way across
                let near = !ui.hot().is_empty() && ui.hot().ends_with(id.as_str()) || ui.focus().ends_with(id.as_str()); let k = ui.glide(&format!("row{id}"), if near { 1.0 } else { 0.0 }, 120.0);
                let mut acts: Vec<(&'static str, &str, &'static str)> = vec![]; match d.state.as_str() { "active" if d.checking() => acts.push(("x", "Cancel", "cancel")), "active" => acts.extend([("pause", "Pause", "pause"), ("x", "Cancel", "cancel")]), "paused" => acts.extend([("play", "Resume", "resume"), ("x", "Cancel", "cancel")]), "done" if here => acts.extend([("folder", "Show in folder", "folder"), ("external-link", "Open", "launch")]), _ => { if d.can_resume && !done { acts.push(("play", "Resume", "resume")) } acts.push(("x", "Remove from list", "remove")) } }
                let (left, side) = (60.0, acts.len() as f32 * 34.0 + 10.0); let room = wide - left - if run { side } else { 18.0 }; let f = font(13.5).bold().line(20.0); let t = layout(&name, f, room, !run, Align::Left); let lines = if run { 20.0 } else { t.size().1.min(40.0) }; let r = Rect::new(0.0, y, wide, lines + if run { 42.0 } else { 32.0 }); y += r.h;
                if k > 0.0 { ui.pen.fill(r, 0.0, p.hover.fade(k)) } let s = if !here { "Moved or deleted".into() } else if done { format!("{} \u{2022} {}", download_status(&d), shell::ago(d.time)) } else if run { brief(&d) } else { download_status(&d) };
                let open = done && here; if open { let i = id.clone(); ui.add(El { rect: r, arrow: true, since, focusable: true, ..act(format!("open{id}"), name.clone(), move || downloads::act(&i, "open")) }); if ui.focus() == format!("open{id}") { ui.pen.outline(r.inset(2.0), 8.0, 2.0, p.accent) } } else { ui.note(&name, Rect::new(left, r.y + 6.0, room, lines)) }
                let ir = Rect::new(23.0, r.y + 7.0, 22.0, 22.0); let faint = if here && matches!(d.state.as_str(), "done" | "active" | "paused") { 1.0 } else { 0.45 }; match fileicon::get(&d.path) { Some(i) => ui.pen.picture(&i, ir, faint), None => ui.pen.icon("file", ir, 19.0, p.text2.fade(faint)) }
                ui.clip(Rect::new(left, r.y + 6.0, room, lines)); ui.draw_text(left, r.y + 6.0, &t, p.text.fade(if faint < 1.0 { 0.7 } else { 1.0 })); ui.unclip(); let sr = Rect::new(left, r.y + 6.0 + lines, room, 18.0); ui.line(&s, sr, font(12.0), if d.state == "failed" { p.danger } else { p.text2 }); ui.note(&s, sr);
                if run {
                    let b = Rect::new(left, r.bottom() - 11.0, room - 6.0, 4.0); ui.pen.fill(b, 2.0, p.line); let c = if d.state == "paused" { p.text2 } else { p.accent };
                    if d.total > 0 { let to = (d.received as f32 / d.total as f32).clamp(0.0, 1.0); let v = ui.glide(&format!("bar{id}"), to, 600.0); if v > 0.0 { ui.pen.fill(Rect { w: (b.w * v).max(4.0), ..b }, 2.0, c) } } else if d.state == "active" { ui.again(); let t = began.elapsed().as_secs_f32() * 0.8 % 1.3 - 0.3; let (a, z) = ((b.x + b.w * t).max(b.x), (b.x + b.w * (t + 0.3)).min(b.right())); if z > a { ui.pen.fill(Rect { x: a, w: z - a, ..b }, 2.0, c) } }
                }
                // buttons come in over the end of a long name, on a backing that hides what's under them
                let shown = if run { 1.0 } else { k }; let mut x = wide - side; if !run && k > 0.0 { let b = Rect::new(x - 6.0, r.y, side + 6.0, r.h); ui.pen.fill(b, 0.0, p.raised.fade(k)); ui.pen.fill(b, 0.0, p.hover.fade(k)) }
                for (icon, what, a) in acts { let i = id.clone(); let go = if a == "launch" { "open" } else { a }; ui.icon_button(Rect::new(x, r.y + 4.0, 31.0, 31.0), icon, 17.0, p.text.fade(shown), El { tip: what.into(), since, ..act(format!("{a}{id}"), what, move || downloads::act(&i, go)) }); x += 34.0 }
            }
            if show > 0.0 { ui.unclip(); y = end } if full > show + 0.5 {
                let h = (show * show / full).max(28.0); let k = ui.glide("bar", if ui.hot() == "bar" { 1.0 } else { 0.0 }, 130.0); let top = view.y + (show - h) * at / (full - show); ui.pen.fill(Rect::new(wide - 6.0 - k, top + 2.0, 4.0 + k, h - 4.0), 2.5, p.text2.fade(0.35 + 0.35 * k)); ui.add(El { id: "bar".into(), rect: Rect::new(wide - 10.0, top, 10.0, h), name: "Scroll".into(), arrow: true, press: Some(Rc::new(|_| {})), ..Default::default() });
            }
            let r = Rect::new(0.0, y + 4.0, wide, 44.0); let w1 = w.clone(); let k = ui.glide("rowall", if ui.hot() == "all" { 1.0 } else { 0.0 }, 120.0); if k > 0.0 { ui.pen.fill(r, 0.0, p.hover.fade(k)) } if ui.focus() == "all" { ui.pen.outline(r.inset(2.0), 8.0, 2.0, p.accent) } ui.add(El { rect: r, focusable: true, ..act("all", "Full download history", move || { popup::close_all(); w1.open_internal("downloads") }) }); ui.line("Full download history", Rect::new(20.0, r.y, 240.0, r.h), font(13.5).bold(), p.text); ui.pen.icon("external-link", Rect::new(wide - 40.0, r.y, 20.0, r.h), 17.0, p.text2); ui.want(wide, y + 54.0)
        }) else { return }; let me = Rc::downgrade(self); p.on_closed(move || if let Some(w) = me.upgrade() { w.downloads_panel.borrow_mut().take(); }); *self.downloads_panel.borrow_mut() = Some(p.clone());
        p.surface.finger.set(true);
        // pressing on a finished file and moving away takes the file along
        let q = Rc::downgrade(&p); let to = { let (sc, sp) = (scroll.clone(), span.clone()); move |v: f32| { let (show, full) = sp.get(); sc.set(v.clamp(0.0, (full - show).max(0.0))); if let Some(p) = q.upgrade() { p.redraw() } } };
        let (sc, t1) = (scroll.clone(), to.clone()); *p.surface.wheel.borrow_mut() = Some(Rc::new(move |_, d| t1(sc.get() - d * 90.0)));
        let (sc, sp, t1) = (scroll.clone(), span.clone(), to.clone()); *p.keys.borrow_mut() = Some(Rc::new(move |k| { let (show, full) = sp.get(); if full <= show { return false } let page = show - 40.0; match VIRTUAL_KEY(k) { VK_DOWN => t1(sc.get() + 60.0), VK_UP => t1(sc.get() - 60.0), VK_NEXT => t1(sc.get() + page), VK_PRIOR => t1(sc.get() - page), VK_HOME => t1(0.0), VK_END => t1(f32::MAX), _ => return false } true }));
        let bar: Rc<Cell<Option<(f32, f32)>>> = Default::default(); let (b1, sc) = (bar.clone(), scroll.clone());
        let held: Rc<RefCell<Option<(String, f32, f32)>>> = Default::default(); let (h1, s1) = (held.clone(), Rc::downgrade(&p.surface)); *p.surface.grab.borrow_mut() = Some(Rc::new(move |x, y, _| { let id = s1.upgrade().and_then(|s| s.hit(x, y)).map(|e| e.id); b1.set((id.as_deref() == Some("bar")).then(|| (y, sc.get()))); let id = id.and_then(|i| i.strip_prefix("open").map(String::from)); *h1.borrow_mut() = id.map(|i| (i, x, y)) }));
        let p1 = Rc::downgrade(&p); *p.surface.drag.borrow_mut() = Some(Rc::new(move |x, y, done| {
            if done { held.borrow_mut().take(); bar.set(None); return } if let Some((from, was)) = bar.get() { let (show, full) = span.get(); let h = (show * show / full.max(1.0)).max(28.0); return to(was + (y - from) * (full - show) / (show - h).max(1.0)) } let far = held.borrow().as_ref().is_some_and(|h| (h.1 - x).abs() + (h.2 - y).abs() > 6.0); if !far { return } let Some((id, ..)) = held.borrow_mut().take() else { return }; let (Some(p), Some(d)) = (p1.upgrade(), downloads::find(&id)) else { return };
            exec::post(move || { popup::hide_tip(); p.holds.set(true); let _ = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture() }; shell::drag_file(p.surface.hwnd(), &d.path); p.holds.set(false); p.surface.set_hot(None); p.redraw() })
        })); p.show()
    }
}

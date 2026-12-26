//! The row of tabs.
use super::gfx::{Rect, font};
use super::surface::{El, Role, Ui, act};
use super::window::Window;
use super::menus;
use crate::core::{omnibox, session, settings, shell};
use crate::engine::tab::{State, Tab};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;
use url::Url;

const MIN: f32 = 78.0; const MAX: f32 = 228.0; const PINNED: f32 = 42.0; const GAP: f32 = 3.0;
struct Drag { id: u32, grab: f32, start: f32, x: f32, moved: bool }
#[derive(Default)]
pub struct Strip { before: Cell<(usize, f32)>, held: Cell<f32>, scroll: Cell<f32>, drag: RefCell<Option<Drag>>, at: Cell<Rect>, reveal: Cell<Option<u32>>, born: Cell<Option<Instant>> }

impl Strip {
    /// Width of an ordinary tab when `extra` more are open than there really are.
    fn tab_width(&self, w: &Window, room: f32, extra: usize) -> f32 { let t = w.tabs.borrow(); let pinned = t.iter().filter(|t| t.pinned.get()).count(); let n = t.len() - pinned + extra; if n == 0 { return MAX } ((room - pinned as f32 * (PINNED + GAP)) / n as f32 - GAP).clamp(MIN, MAX) }
    /// Closing several in a row shouldn't move the next close button out from under the pointer.
    pub fn hold(&self, w: &Window) { self.held.set(self.tab_width(w, self.at.get().w, 0)) }
    pub fn reveal(&self, t: &Tab) { self.reveal.set(Some(t.id)); self.born.set(Some(Instant::now())) }
    pub fn wheel(&self, y: f32, by: f32, w: &Window) { if y < self.at.get().bottom() { self.scroll.set(self.scroll.get() - by * 90.0); w.redraw() } }

    /// Draws the tabs in the room given and says where the last one ends.
    pub fn draw(&self, ui: &mut Ui, w: &Rc<Window>, r: Rect) -> f32 {
        self.at.set(r); let tabs = w.tabs.borrow().clone(); let inside = tabs.iter().any(|t| ui.is_hot(&format!("tab{}", t.id)) || ui.is_hot(&format!("close{}", t.id)) || ui.is_hot(&format!("sound{}", t.id))); if self.held.get() > 0.0 && !inside && !ui.is_hot("strip") { self.held.set(0.0) }
        let width = self.tab_width(w, r.w, 0); let width = if self.held.get() > 0.0 { width.min(self.held.get()) } else { width };
        let mut x = 0.0; let spots: Vec<(f32, f32)> = tabs.iter().map(|t| { let tw = if t.pinned.get() { PINNED } else { width }; let s = (x, tw); x += tw + GAP; s }).collect(); let content = (x - GAP).max(0.0); let mut scroll = self.scroll.get();
        if let Some(i) = self.reveal.take().and_then(|id| tabs.iter().position(|t| t.id == id)) { let (sx, sw) = spots[i]; if sx < scroll { scroll = sx } else if sx + sw > scroll + r.w { scroll = sx + sw - r.w } } scroll = scroll.clamp(0.0, (content - r.w).max(0.0)); self.scroll.set(scroll);
        let end = r.x + content.min(r.w); let active = w.active().map(|t| t.id); ui.add(El { id: "strip".into(), rect: r, role: Role::Tabs, name: "Tabs".into(), ..Default::default() });
        ui.forget(|k| k.strip_prefix("tx").or_else(|| k.strip_prefix("tw")).or_else(|| k.strip_prefix("th")).or_else(|| k.strip_prefix("tf")).is_none_or(|id| tabs.iter().any(|t| id == t.id.to_string())));
        let drag = self.drag.borrow().as_ref().filter(|d| d.moved).map(|d| (d.id, d.x)); let mut places = vec![];
        // a new tab grows into place with the + button at its edge; a resized window, or many tabs at once, is simply there
        let now = (tabs.len(), r.w); let was = self.before.replace(now); let still = now.1 != was.1 || was.0 == 0 || now.0 > was.0 + 1; const MS: f32 = 300.0;
        for (t, (sx, sw)) in tabs.iter().zip(&spots) {
            let to = r.x + sx - scroll; let wide = format!("tw{}", t.id); let tw = if still { ui.jump(&wide, *sw); *sw } else { ui.glide_from(&wide, 24f32.min(*sw), *sw, MS) }; let key = format!("tx{}", t.id);
            let tx = match drag { Some((id, dx)) if id == t.id => { ui.jump(&key, dx); dx } _ if still => { ui.jump(&key, to); to } _ => ui.glide_from(&key, to, to, MS) }; places.push((t, Rect::new(tx, r.y, tw, r.h)));
        }
        let crowded = content > r.w + 0.5; if crowded { ui.clip(Rect::new(r.x - 8.0, r.y, r.w + 16.0, r.h)) }
        // the one in front is drawn last, over its neighbours
        let edge: f32 = if drag.is_some() { 0.0 } else { places.last().map_or(0.0, |x| x.1.right()) };
        places.sort_by_key(|(t, _)| (Some(t.id) == active) as u8 + 2 * (drag.is_some_and(|d| d.0 == t.id)) as u8); let from = ui.count(); for (t, b) in places { let full = if t.pinned.get() { PINNED } else { width }; self.tab(ui, w, t, b, Some(t.id) == active, b.w / full) }
        ui.sort_from(from, |id| { let n = id.trim_start_matches(char::is_alphabetic); tabs.iter().position(|t| t.id.to_string() == n) }); // but listed left to right, for screen readers
        if crowded { ui.unclip() }
        if still { ui.jump("plus", end); end } else { ui.glide_from("plus", end, end, MS).max(edge.min(end)) } // the + button keeps to the last tab
    }

    fn tab(&self, ui: &mut Ui, w: &Rc<Window>, t: &Rc<Tab>, r: Rect, on: bool, grown: f32) {
        let attached = settings::cur().tab_style == "attached"; let (id, close, sound) = (format!("tab{}", t.id), format!("close{}", t.id), format!("sound{}", t.id)); let hot = ui.is_hot(&id) || ui.is_hot(&close) || ui.is_hot(&sound); let pinned = t.pinned.get(); let state = t.state.get(); let loading = t.loading.get();
        let asleep = state == State::Suspended && !loading && !on; let p = ui.p; let lift = ui.glide(&format!("th{}", t.id), if hot && !on { 1.0 } else { 0.0 }, if hot { 130.0 } else { 260.0 }); let title = t.display_title();
        if on && attached { let (l, t, e, b) = (r.x, r.y + 6.0, r.right(), r.bottom()); if r.w > 24.0 { ui.pen.path(&format!("M {} {b} A 8 8 0 0 0 {l} {} V {} A 10 10 0 0 1 {} {t} H {} A 10 10 0 0 1 {e} {} V {} A 8 8 0 0 0 {} {b} Z", l - 8.0, b - 8.0, t + 10.0, l + 10.0, e - 10.0, t + 10.0, b - 8.0, e + 8.0), p.surface, 0.0) } }
        else { let plate = Rect::new(r.x, r.y + 5.0, r.w, r.h - 10.0); let k = ui.glide(&format!("tf{}", t.id), if on { 1.0 } else { 0.0 }, 240.0); if k < 1.0 { ui.pen.fill(plate, 10.0, p.hover.fade((0.5 + 0.5 * lift) * (1.0 - k))) } if k > 0.6 { ui.pen.shadow(plate, 10.0) } if k > 0.0 { ui.pen.fill(plate, 10.0, p.surface.fade(k)) } }
        self.tab_element(ui, w, t, r, on, &id, &title);
        let y = r.y + if attached { 3.0 } else { 0.0 }; let mid = |x: f32, w: f32| Rect::new(x, y, w, r.h); let ix = r.x + if pinned { 13.0 } else { 11.0 }; if r.w < 30.0 || grown < 0.4 { return } let ir = mid(ix, 16.0).center(16.0, 16.0);
        if loading { let a = t.last_active.get().elapsed().as_secs_f32() * 7.85; let (s, c) = a.sin_cos(); let (cx, cy, k) = (ir.x + 8.0, ir.y + 8.0, 6.5); if ui.can_move() { ui.again() } ui.pen.path(&format!("M {:.2} {:.2} A {k} {k} 0 0 1 {:.2} {:.2}", cx + s * k, cy - c * k, cx + c * k, cy + s * k), p.accent, 2.0) }
        else if let Some(i) = &*t.icon.borrow() { ui.site_icon(i, ir, if asleep { 0.5 } else { 1.0 }) }
        else { match own_icon(t) { "mark" => ui.pen.solid("mark", ir, 16.0, p.accent), i => ui.pen.icon(i, ir, 15.0, p.text2) } }
        if asleep { let (x, y) = (ir.right() - 0.5, ir.bottom() - 0.5); ui.pen.dot(x, y, 4.2, w.frame_colour()); ui.pen.dot(x, y, 2.8, p.text2) }
        if pinned { return } let closes = on || r.w > 104.0 || hot && r.w > 60.0; let sounding = t.audible.get() || t.muted.get(); let room = r.w - 35.0 - if closes { 28.0 } else { 10.0 } - if sounding { 21.0 } else { 0.0 };
        if room > 8.0 { ui.line(&title, mid(r.x + 35.0, room), font(12.5), p.text.fade(if asleep { 0.6 } else if on { 1.0 } else { 0.88 })); }
        if sounding { let m = t.muted.get(); let (a, b) = (w.clone(), t.clone()); ui.icon_button(mid(r.right() - if closes { 48.0 } else { 27.0 }, 20.0).center(20.0, 20.0), if m { "volume-x" } else { "volume-2" }, 13.0, p.text, act(sound, if m { "Unmute tab" } else { "Mute tab" }, move || a.toggle_mute(&b))) }
        if closes { let (a, b, c) = (w.clone(), t.clone(), (w.clone(), t.clone())); ui.icon_button(mid(r.right() - 27.0, 20.0).center(20.0, 20.0), "x", 13.0, p.text, El { middle: Some(Rc::new(move || c.0.close_tab(&c.1, true))), ..act(close, "Close tab", move || a.close_tab(&b, true)) }) }
    }

    fn tab_element(&self, ui: &mut Ui, w: &Rc<Window>, t: &Rc<Tab>, r: Rect, on: bool, id: &str, title: &str) {
        let (a, b, c, d) = ((w.clone(), t.clone()), (w.clone(), t.clone()), (w.clone(), t.clone()), (w.clone(), t.clone())); let left = r.x;
        ui.add(El {
            id: id.into(), rect: r, role: Role::Tab, name: title.into(), status: match t.state.get() { State::Live => "Live", State::Frozen => "Frozen", State::Suspended => "Suspended", State::Crashed => "Crashed" }, selected: on, focusable: on, tip: tip(t),
            click: Some(Rc::new(move || a.0.activate(&a.1))), middle: Some(Rc::new(move || b.0.close_tab(&b.1, true))), right: Some(Rc::new(move || { menus::at_mouse(c.0.hwnd(), c.0.private, c.0.tab_menu(&c.1)); })),
            press: Some(Rc::new(move |x| { d.0.activate(&d.1); *d.0.strip.drag.borrow_mut() = Some(Drag { id: d.1.id, grab: x, start: left + x, x: left, moved: false }) })), ..Default::default()
        });
    }

    /// Follows the pointer while a tab is being dragged, and swaps it with whichever tab it's over.
    pub fn drag(&self, w: &Rc<Window>, x: f32, done: bool) {
        let r = self.at.get(); if done { if self.drag.borrow_mut().take().is_some_and(|d| d.moved) { w.redraw() } return }
        let (id, left) = { let mut d = self.drag.borrow_mut(); let Some(d) = d.as_mut() else { return }; if !d.moved && (x - d.start).abs() < 5.0 { return } d.moved = true; let width = if w.tabs.borrow().iter().any(|t| t.id == d.id && t.pinned.get()) { PINNED } else { self.tab_width(w, r.w, 0) }; d.x = (x - d.grab).clamp(r.x, (r.right() - width).max(r.x)); (d.id, d.x) };
        let moved = { let mut tabs = w.tabs.borrow_mut(); let Some(me) = tabs.iter().position(|t| t.id == id) else { return }; let normal = { let pinned = tabs.iter().filter(|t| t.pinned.get()).count(); let n = tabs.len() - pinned; if n == 0 { MAX } else { ((r.w - pinned as f32 * (PINNED + GAP)) / n as f32 - GAP).clamp(MIN, MAX) } }; let width = |t: &Tab| if t.pinned.get() { PINNED } else { normal };
            let mid = left - r.x + width(&tabs[me]) / 2.0 + self.scroll.get(); let mut at = 0.0; let mut target = me; for (i, t) in tabs.iter().enumerate() { let tw = width(t) + GAP; if mid >= at && mid < at + tw { target = i; break } at += tw }
            if target != me && tabs[target].pinned.get() == tabs[me].pinned.get() { let t = tabs.remove(me); tabs.insert(target, t); true } else { false } };
        if moved { session::changed() } w.redraw();
    }
}

fn own_icon(t: &Tab) -> &'static str {
    if t.state.get() == State::Crashed { return "circle-alert" } if t.private && t.is_internal() { return "eye-off" } let u = t.url.borrow(); if !u.starts_with("starzline://") { return if u.is_empty() { "mark" } else { "globe" } }
    match Url::parse(&u).ok().and_then(|u| u.host_str().map(str::to_string)).as_deref() { Some("settings") => "settings", Some("history") => "history", Some("bookmarks") => "bookmark", Some("downloads") => "download", Some("memory") => "gauge", Some("extensions") => "puzzle", _ => "mark" }
}
fn tip(t: &Tab) -> String {
    let mut s = t.display_title(); let host = omnibox::host_of(&t.url.borrow()); if !t.is_internal() && !host.is_empty() { s += "\n"; s += &host }
    match t.state.get() { State::Suspended if t.before.get() > 0 => s += &format!("\nSuspended. It was using {}.", shell::size(t.before.get() as f64)), State::Suspended if !t.loading.get() => s += "\nNot loaded yet, so it's using no memory.", State::Frozen => s += "\nPaused in the background", State::Crashed => s += "\nThis page crashed", _ => {} } s
}

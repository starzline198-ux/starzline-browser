//! One window: its frame, tabs and toolbar, and what every click and key does.
use super::gfx::{Rect, font, measure};
use super::input::{self, Edit, alt, ctrl, shift};
use super::menus::{self, Item, item, line};
use super::pane::{self, Shape};
use super::popup;
use super::side;
use super::surface::{El, Role, Surface, Ui, act};
use super::tab::{Place, Tab, folder_name};
use super::theme::{self, Color, Palette};
use crate::core::{self, settings};
use crate::events::Event;
use crate::list::Entry;
use crate::ops::{self, Job};
use crate::{app, clip, default, drop, exec, places, shell};
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CAPTION: f32 = 45.0; const TABS: f32 = 42.0; const TOOLS: f32 = 46.0; const FOOT: f32 = 28.0; const SIDE: f32 = 212.0;
/// What the mouse is doing while its button is down.
pub enum Hold { Bar { grab: f32, track: Rect, tall: f32 }, Band { from: (f32, f32), before: BTreeSet<u32> }, Files { from: (f32, f32) }, Tab { id: u32, grab: f32, start: f32, x: f32, moved: bool } }

pub struct Window {
    me: Weak<Window>, surface: RefCell<Option<Rc<Surface>>>, pub tabs: RefCell<Vec<Rc<Tab>>>, active: RefCell<Option<Rc<Tab>>>, closed: RefCell<Vec<Place>>, before: Cell<(usize, f32)>, strip: Cell<Rect>, wide_tab: Cell<f32>,
    address: RefCell<Option<Rc<Edit>>>, search: RefCell<Option<Rc<Edit>>>, editing: Cell<bool>, pub renaming: RefCell<Option<(PathBuf, Rc<Edit>)>>, then_rename: RefCell<Option<PathBuf>>, typed: RefCell<(String, Option<Instant>)>,
    pub shape: Cell<Shape>, pub seen_scroll: Cell<f32>, pub side_scroll: Cell<f32>, pub hold: RefCell<Option<Hold>>, pub band: Cell<Option<Rect>>, at: Cell<(f32, f32)>, dragged: Cell<bool>, was_picked: Cell<bool>, pub by_keys: Cell<bool>,
    drops: RefCell<Vec<(Rect, PathBuf)>>, drop_lit: Cell<Option<Rect>>, working: Cell<u32>, last_focus: Cell<HWND>, ready: Cell<bool>,
    /// Someone asked to close it while files were still being worked on.
    leaving: Cell<bool>,
}

impl Window {
    pub fn create() -> Option<Rc<Self>> {
        let w = Rc::new_cyclic(|me| Self { me: me.clone(), surface: Default::default(), tabs: Default::default(), active: Default::default(), closed: Default::default(), before: Default::default(), strip: Default::default(), wide_tab: Cell::new(0.0), address: Default::default(), search: Default::default(), editing: Cell::new(false), renaming: Default::default(), then_rename: Default::default(), typed: Default::default(), shape: Default::default(), seen_scroll: Cell::new(0.0), side_scroll: Cell::new(0.0), hold: Default::default(), band: Cell::new(None), at: Default::default(), dragged: Cell::new(false), was_picked: Cell::new(false), by_keys: Cell::new(false), drops: Default::default(), drop_lit: Cell::new(None), working: Cell::new(0), last_focus: Default::default(), ready: Cell::new(false), leaving: Cell::new(false) });
        let ((x, y, cx, cy), max) = place(); let (a, b) = (w.me.clone(), w.me.clone()); let hook = Box::new(move |h: HWND, m: u32, wp: WPARAM, lp: LPARAM| a.upgrade().and_then(|w| w.message(h, m, wp, lp)));
        let s = Surface::new(None, "Starzline Files", WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, Default::default(), (x, y, cx, cy), false, Some(hook), move |ui| if let Some(w) = b.upgrade() { w.draw(ui) })?; let h = s.hwnd();
        let (a, b, c) = (w.me.clone(), w.me.clone(), w.me.clone()); *s.wheel.borrow_mut() = Some(Rc::new(move |_, by| if let Some(w) = a.upgrade() { w.wheel(by) })); *s.grab.borrow_mut() = Some(Rc::new(move |x, y, _| if let Some(w) = b.upgrade() { w.at.set((x, y)); w.dragged.set(false); *w.hold.borrow_mut() = None })); *s.drag.borrow_mut() = Some(Rc::new(move |x, y, done| if let Some(w) = c.upgrade() { w.dragging(x, y, done) })); s.finger.set(true); *w.surface.borrow_mut() = Some(s);
        unsafe { let m = MARGINS { cyTopHeight: 1, ..Default::default() }; let _ = DwmExtendFrameIntoClientArea(h, &m); app::set_icons(h); let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
        w.boxes(h); w.colour_frame(); drop::accept(w.me.clone(), h); let _ = unsafe { ShowWindow(h, if max { SW_SHOWMAXIMIZED } else { SW_SHOW }) }; w.ready.set(true); Some(w)
    }
    fn boxes(self: &Rc<Self>, h: HWND) {
        let (Some(a), Some(s)) = (Edit::new(h, "Address", 13.0, false), Edit::new(h, "Search", 13.0, false)) else { return };
        let (x, y) = (self.me.clone(), self.me.clone()); *a.on_focus.borrow_mut() = Some(Rc::new(move |on| if let Some(w) = x.upgrade() { w.edit_address(on) })); *a.on_key.borrow_mut() = Some(Rc::new(move |k| { let Some(w) = y.upgrade() else { return false }; match VIRTUAL_KEY(k) { VK_RETURN => { let t = w.address.borrow().as_ref().map(|a| a.text()).unwrap_or_default(); w.take_focus(); w.go_to(&t); true } VK_ESCAPE => { w.take_focus(); true } _ => false } }));
        let (x, y) = (self.me.clone(), self.me.clone()); *s.on_change.borrow_mut() = Some(Rc::new(move || if let Some(w) = x.upgrade() && let Some(t) = w.active() { let q = w.search.borrow().as_ref().map(|s| s.text()).unwrap_or_default(); t.look_for(&w, &q) })); *s.on_key.borrow_mut() = Some(Rc::new(move |k| { let Some(w) = y.upgrade() else { return false }; match VIRTUAL_KEY(k) { VK_ESCAPE => { w.end_search(); true } VK_RETURN | VK_DOWN => { w.take_focus(); w.by_keys.set(true); if let Some(t) = w.active() && t.count() > 0 { t.pick_only(0); t.reveal.set(Some(0)); w.redraw() } true } _ => false } }));
        *self.address.borrow_mut() = Some(a); *self.search.borrow_mut() = Some(s)
    }
    pub fn surface(&self) -> Rc<Surface> { self.surface.borrow().clone().expect("the window has been made") }
    pub fn hwnd(&self) -> HWND { self.surface.borrow().as_ref().map(|s| s.hwnd()).unwrap_or_default() }
    pub fn active(&self) -> Option<Rc<Tab>> { self.active.borrow().clone() }
    pub fn redraw(&self) { if let Some(s) = &*self.surface.borrow() { s.redraw() } }
    pub fn minimized(&self) -> bool { unsafe { IsIconic(self.hwnd()).as_bool() } }
    fn maximized(&self) -> bool { unsafe { IsZoomed(self.hwnd()).as_bool() } }
    pub fn come_forward(&self) { unsafe { if self.minimized() { let _ = ShowWindow(self.hwnd(), SW_RESTORE); } let _ = SetForegroundWindow(self.hwnd()); } }
    pub fn toast(&self, text: &str) { let s = self.surface(); let r = self.body(); popup::toast(s.hwnd(), false, s.to_screen(r), text) }
    /// Puts the keyboard on the files.
    fn take_focus(&self) { self.surface().set_focus(None, false); let _ = unsafe { SetFocus(Some(self.hwnd())) }; }
    /// Between the frame and the page.
    pub fn side_colour(p: &Palette) -> Color { p.surface.mix(p.frame, if p.dark { 0.45 } else { 0.22 }) }

    // ---------- drawing ----------

    fn side_wide(&self) -> f32 { if self.surface().size().0 < 640.0 { 0.0 } else { SIDE } }
    /// Where the files go.
    fn body(&self) -> Rect { let (w, h) = self.surface().size(); let s = self.side_wide(); Rect::new(s, TABS + TOOLS, (w - s).max(1.0), (h - TABS - TOOLS - FOOT).max(1.0)) }
    pub fn takes_drops(&self, r: Rect, p: PathBuf) { self.drops.borrow_mut().push((r, p)) }

    fn draw(self: &Rc<Self>, ui: &mut Ui) {
        self.drops.borrow_mut().clear(); let p = ui.p; let wide = ui.w; ui.pen.fill(Rect::new(0.0, 0.0, wide, TABS + 14.0), 0.0, p.frame); ui.pen.fill(Rect::new(0.0, TABS, wide, TOOLS), 12.0, p.surface); ui.pen.fill(Rect::new(0.0, TABS + 12.0, wide, TOOLS - 12.0), 0.0, p.surface);
        let end = self.draw_tabs(ui, Rect::new(8.0, 0.0, (wide - 3.0 * CAPTION - 60.0).max(60.0), TABS)); self.tool(ui, Rect::new(end + 5.0, 7.0, 30.0, 28.0), "plus", "New tab", "Ctrl+T", false, |w| { w.open_tab(Place::Home, true); }); self.draw_caption(ui);
        let r = self.body(); if r.x > 0.0 { side::draw(ui, self, Rect::new(0.0, r.y, r.x, r.h + FOOT)) } pane::draw(ui, self, r); self.draw_tools(ui); self.draw_foot(ui, Rect::new(r.x, r.bottom(), r.w, FOOT));
        if let Some(r) = self.drop_lit.get() { ui.pen.fill(r, 8.0, p.accent.fade(0.14)); ui.pen.outline(r, 8.0, 2.0, p.accent) }
        // a box whose file has scrolled away or gone must not stay behind
        if self.renaming.borrow().is_some() && !self.tabs.borrow().is_empty() && self.active().is_some_and(|t| { let s = self.shape.get(); let y = self.seen_scroll.get(); let gone = self.renaming.borrow().as_ref().map(|r| r.0.clone()); !s.touching(Rect::new(0.0, y, 1e5, s.body.h)).into_iter().any(|n| t.entry(n).map(|e| e.path) == gone) }) && let Some((_, b)) = &*self.renaming.borrow() { b.show(false) }
    }
    fn tool(self: &Rc<Self>, ui: &mut Ui, r: Rect, icon: &'static str, name: &str, keys: &str, off: bool, f: fn(&Rc<Window>)) { let me = self.clone(); let c = ui.p.text; ui.icon_button(r, icon, 17.0, c, El { off, tip: if keys.is_empty() { name.into() } else { format!("{name} ({keys})") }, ..act(name, name, move || f(&me)) }) }
    fn draw_caption(self: &Rc<Self>, ui: &mut Ui) {
        let p = ui.p; let max = self.maximized(); for (n, (id, name, shape)) in [("min", "Minimize", "M 0 5.5 H 10"), ("max", if max { "Restore" } else { "Maximize" }, if max { "M 2.5 2.5 V 0.5 H 9.5 V 7.5 H 7.5 M 0.5 2.5 H 7.5 V 9.5 H 0.5 Z" } else { "M 0.5 0.5 H 9.5 V 9.5 H 0.5 Z" }), ("close", "Close", "M 0.5 0.5 L 9.5 9.5 M 9.5 0.5 L 0.5 9.5")].into_iter().enumerate() {
            let r = Rect::new(ui.w - (3 - n) as f32 * CAPTION, 0.0, CAPTION, 34.0); let k = ui.lit(id, true); let red = k > 0.5 && id == "close"; if k > 0.0 { ui.pen.fill(r, 0.0, if id == "close" { Color::of((0xC4, 0x2B, 0x1C)) } else { p.hover }.fade(k)) } let b = r.center(10.0, 10.0); ui.pen.shape_at(shape, b.x, b.y, if red { Color::of((255, 255, 255)) } else { p.text }, 1.0);
            let me = self.clone(); ui.add(El { rect: r, arrow: true, ..act(id, name, move || { let h = me.hwnd(); unsafe { match id { "min" => { let _ = ShowWindow(h, SW_MINIMIZE); } "max" => { let _ = ShowWindow(h, if me.maximized() { SW_RESTORE } else { SW_MAXIMIZE }); } _ => { let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); } } } }) });
        }
    }
    fn draw_tabs(self: &Rc<Self>, ui: &mut Ui, r: Rect) -> f32 {
        self.strip.set(r); let tabs = self.tabs.borrow().clone(); let p = ui.p; const GAP: f32 = 3.0; const MS: f32 = 300.0; let n = tabs.len().max(1) as f32; let w = ((r.w + GAP) / n - GAP).clamp(46.0, 220.0); self.wide_tab.set(w); let end = r.x + (n * (w + GAP) - GAP).min(r.w); let front = self.active().map(|t| t.id); ui.add(El { id: "strip".into(), rect: r, role: Role::Tabs, name: "Tabs".into(), ..Default::default() });
        ui.forget(|k| k.strip_prefix("tx").or_else(|| k.strip_prefix("tw")).or_else(|| k.strip_prefix("tf")).is_none_or(|i| tabs.iter().any(|t| t.id.to_string() == i))); let now = (tabs.len(), r.w); let was = self.before.replace(now); let still = was.0 == 0 || was.1 != now.1; let held = match &*self.hold.borrow() { Some(Hold::Tab { id, x, moved: true, .. }) => Some((*id, *x)), _ => None };
        let mut spots = vec![]; for (i, t) in tabs.iter().enumerate() { let to = r.x + i as f32 * (w + GAP); let (kx, kw) = (format!("tx{}", t.id), format!("tw{}", t.id)); if still { ui.jump(&kx, to); ui.jump(&kw, w) } let tw = ui.glide_from(&kw, 24.0, w, MS); let tx = match held { Some((id, x)) if id == t.id => { ui.jump(&kx, x); x } _ => ui.glide_from(&kx, to, to, MS) }; spots.push((t.clone(), Rect::new(tx, r.y, tw, r.h))) } spots.sort_by_key(|(t, _)| (Some(t.id) == front) as u8);
        ui.clip(Rect::new(r.x - 8.0, r.y, r.w + 16.0, r.h)); let from = ui.count(); for (t, b) in spots {
            let on = Some(t.id) == front; let (id, close) = (format!("tab{}", t.id), format!("close{}", t.id)); let hot = ui.is_hot(&id) || ui.is_hot(&close); let lift = ui.glide(&format!("th{}", t.id), if hot && !on { 1.0 } else { 0.0 }, 180.0); let k = ui.glide(&format!("tf{}", t.id), if on { 1.0 } else { 0.0 }, 240.0); let plate = Rect::new(b.x, b.y + 5.0, b.w, b.h - 10.0); if k < 1.0 { ui.pen.fill(plate, 10.0, p.hover.fade((0.5 + 0.5 * lift) * (1.0 - k))) } if k > 0.0 { ui.pen.fill(plate, 10.0, p.surface.fade(k)) }
            let place = t.place(); let name = place.name(); let (a, c, d) = ((self.clone(), t.clone()), (self.clone(), t.clone()), (self.clone(), t.clone())); let left = b.x; ui.add(El { id, rect: b, role: Role::Tab, name: name.clone(), selected: on, focusable: on, tip: place.folder().map_or(name.clone(), |p| format!("{name}\n{}", p.display())), click: Some(Rc::new({ let a = a.clone(); move || a.0.activate(&a.1) })), middle: Some(Rc::new(move || c.0.close_tab(&c.1))), right: Some(Rc::new(move || d.0.tab_menu(&d.1))), press: Some(Rc::new(move |x| { a.0.activate(&a.1); *a.0.hold.borrow_mut() = Some(Hold::Tab { id: a.1.id, grab: x, start: left + x, x: left, moved: false }) })), ..Default::default() });
            if b.w < 40.0 { continue } let ir = Rect::new(b.x + 11.0, b.y, 16.0, b.h); match &place { Place::Home => ui.pen.icon("house", ir, 15.0, p.text2), Place::Folder(f) => match crate::icons::place(f, 48) { Some(i) => ui.pen.picture(&i, ir.center(16.0, 16.0), 1.0), None => ui.pen.icon("folder", ir, 15.0, p.text2) } }
            let closes = on || b.w > 104.0; let room = b.w - 35.0 - if closes { 28.0 } else { 10.0 }; if room > 8.0 { ui.line(&name, Rect::new(b.x + 35.0, b.y, room, b.h), font(12.5), p.text.fade(if on { 1.0 } else { 0.85 })); } if closes { let (a, t) = (self.clone(), t.clone()); ui.icon_button(Rect::new(b.right() - 27.0, b.y, 20.0, b.h).center(20.0, 20.0), "x", 13.0, p.text, act(close, "Close tab", move || a.close_tab(&t))) }
        } ui.sort_from(from, |id| { let n = id.trim_start_matches(char::is_alphabetic); tabs.iter().position(|t| t.id.to_string() == n) }); ui.unclip(); if still { ui.jump("plus", end); end } else { ui.glide_from("plus", end, end, MS) }
    }
    fn draw_tools(self: &Rc<Self>, ui: &mut Ui) {
        let Some(t) = self.active() else { return }; let wide = ui.w; let y = TABS + 7.0; let mut x = 7.0; let mut put = |ui: &mut Ui, icon, name: &str, keys: &str, off, f: fn(&Rc<Window>)| { self.tool(ui, Rect::new(x, y, 34.0, 32.0), icon, name, keys, off, f); x += 36.0 };
        put(ui, "arrow-left", "Back", "Alt+Left", !t.can_back(), |w| w.step(false)); put(ui, "arrow-right", "Forward", "Alt+Right", !t.can_ahead(), |w| w.step(true)); put(ui, "arrow-up", "Up", "Alt+Up", t.up().is_none(), |w| w.up()); put(ui, "rotate-cw", "Refresh", "F5", false, |w| w.reload()); let left = x + 5.0;
        let mut right = wide - 7.0; let mut end = |ui: &mut Ui, icon, name: &str, keys: &str, off, f: fn(&Rc<Window>)| { right -= 36.0; self.tool(ui, Rect::new(right + 2.0, y, 34.0, 32.0), icon, name, keys, off, f) }; end(ui, "ellipsis-vertical", "Menu", "", false, |w| w.main_menu()); let grid = settings::cur().view == "grid"; end(ui, if grid { "list" } else { "layout-grid" }, if grid { "Show as a list" } else { "Show as pictures" }, "", false, |w| w.flip_view()); end(ui, "folder-plus", "New folder", "Ctrl+Shift+N", t.folder().is_none(), |w| w.new_item(true));
        let sw = if wide < 760.0 { 150.0 } else { 230.0 }; let sr = Rect::new(right - sw - 6.0, TABS + 6.0, sw, 34.0); self.draw_address(ui, &t, Rect::new(left, TABS + 6.0, (sr.x - 8.0 - left).max(60.0), 34.0)); let Some(s) = self.search.borrow().clone() else { return }; let p = ui.p; let on = s.focused(); let hint = match t.place() { Place::Home => "Search your folders".into(), f => format!("Search {}", f.name()) }; if *s.hint.borrow() != hint { *s.hint.borrow_mut() = hint; let _ = unsafe { InvalidateRect(Some(s.hwnd()), None, false) }; }
        ui.pen.fill(sr, 10.0, p.field); if on { ui.pen.outline(sr, 10.0, 1.5, p.accent) } ui.pen.icon("search", Rect::new(sr.x + 10.0, sr.y, 15.0, sr.h), 15.0, p.text2); let full = t.searching(); s.put(Rect::new(sr.x + 33.0, sr.y + 3.0, sr.w - 40.0 - if full { 26.0 } else { 0.0 }, sr.h - 6.0), ui.scale, p.text, p.field, p.text2); s.show(true); let b = s.clone(); ui.add(El { id: "search".into(), auto: "Search", rect: sr, role: Role::Edit, name: "Search".into(), focusable: true, edit: Some(s), text_cursor: true, press: Some(Rc::new(move |_| b.focus())), ..Default::default() });
        if full { let me = self.clone(); ui.icon_button(Rect::new(sr.right() - 29.0, sr.y + 5.0, 24.0, 24.0), "x", 13.0, p.text, act("endsearch", "Clear search", move || me.end_search())) }
    }
    fn draw_address(self: &Rc<Self>, ui: &mut Ui, t: &Rc<Tab>, r: Rect) {
        let Some(a) = self.address.borrow().clone() else { return }; let p = ui.p; let on = self.editing.get(); ui.pen.fill(r, 10.0, p.field); let folder = t.folder(); let full = folder.as_ref().map_or("Home".into(), |f| f.to_string_lossy().into_owned()); let me = self.clone(); a.put(Rect::new(r.x + 12.0, r.y + 3.0, r.w - 22.0, r.h - 6.0), ui.scale, p.text, p.field, p.text2);
        ui.add(El { id: "address".into(), auto: "Address", rect: r, role: Role::Edit, name: "Address".into(), value: full, focusable: true, edit: Some(a.clone()), text_cursor: true, press: Some(Rc::new(move |_| if let Some(a) = me.address.borrow().clone() { a.focus() })), ..Default::default() }); if on { ui.pen.outline(r, 10.0, 1.5, p.accent); a.show(true); return } a.show(false);
        // each folder on the way here, the nearest ones first if there isn't room for all
        let mut parts: Vec<(String, Place)> = folder.iter().flat_map(|f| f.ancestors()).map(|a| (folder_name(a), Place::Folder(a.into()))).collect(); parts.push(("Home".into(), Place::Home)); let f = font(13.0); let widths: Vec<f32> = parts.iter().map(|x| if x.1 == Place::Home { 16.0 } else { measure(&x.0, f).0.min(220.0) } + 16.0).collect(); let room = r.w - 60.0; let mut n = 0; let mut sum = 0.0; while n < parts.len() && (n == 0 || sum + widths[n] + 14.0 <= room) { sum += widths[n] + 14.0; n += 1 } let hidden: Vec<_> = parts.split_off(n); let mut x = r.x + 6.0;
        if !hidden.is_empty() { let me = self.clone(); ui.icon_button(Rect::new(x, r.y + 5.0, 26.0, 24.0), "ellipsis-vertical", 14.0, p.text2, act("more", "Folders above", move || { let l = hidden.iter().map(|(n, p)| { let (w, p) = (me.clone(), p.clone()); item(if p == Place::Home { "house" } else { "folder" }, n.clone(), "", move || w.go(p.clone())) }).collect(); me.under("more", l) })); x += 28.0; ui.pen.icon("chevron-right", Rect::new(x - 2.0, r.y, 12.0, r.h), 11.0, p.text2); x += 12.0 }
        for (i, ((name, place), w)) in parts.iter().zip(&widths).enumerate().rev() {
            let b = Rect::new(x, r.y + 4.0, w.min(r.right() - x - 8.0), r.h - 8.0); if b.w < 12.0 { break } let id = format!("crumb{i}"); let k = ui.lit(&id, true); if k > 0.0 { ui.pen.fill(b, 7.0, p.hover.fade(k)) } if *place == Place::Home { ui.pen.icon("house", b, 15.0, p.text2) } else { ui.line(name, Rect::new(b.x + 8.0, b.y, b.w - 14.0, b.h), f, if i == 0 { p.text } else { p.text2 }); } if let Place::Folder(f) = place { self.takes_drops(b, f.clone()) }
            let (a, c, m) = ((self.clone(), place.clone()), (self.clone(), place.clone()), (self.clone(), place.clone())); ui.add(El { rect: b, say: format!("Go to {name}"), middle: Some(Rc::new(move || { m.0.open_tab(m.1.clone(), false); })), right: Some(Rc::new(move || { let mut l = side::place_menu(&c.0, &c.1); if let Some(f) = c.1.folder() { l.push(item("copy", "Copy address", "", move || copy_text(&f.to_string_lossy()))) } menus::at_mouse(c.0.hwnd(), false, l); })), ..act(id, name.clone(), move || a.0.go(a.1.clone())) }); x += w; if i > 0 { ui.pen.icon("chevron-right", Rect::new(x + 1.0, r.y, 12.0, r.h), 11.0, p.text2.fade(0.8)); x += 14.0 }
        }
    }
    fn draw_foot(&self, ui: &mut Ui, r: Rect) {
        let p = ui.p; ui.pen.fill(r, 0.0, p.surface); let Some(t) = self.active() else { return }; if t.place() != Place::Home || t.searching() { ui.pen.fill(Rect::new(r.x, r.y, r.w, 1.0), 0.0, p.line.fade(0.6)) } let (n, size, dirs) = t.tally(); let all = t.count(); let mut s = if t.place() == Place::Home && !t.searching() { String::new() } else if t.searching() { format!("{} found{}", core::items(all), if t.looking.get() { ", still looking" } else if all >= crate::search::MOST { ". There are more, so try a longer name" } else { "" }) } else { core::items(all) };
        if n > 0 { s += &format!("    {} picked{}", core::number(n), if size > 0 { format!(", {}{}", core::size(size), if dirs { " without the folders" } else { "" }) } else { String::new() }) } if self.working.get() > 0 { s = if s.is_empty() { "Working".into() } else { format!("Working    {s}") } } let b = Rect::new(r.x + 20.0, r.y, r.w * 0.66, r.h); ui.line(&s, b, font(12.0), p.text2); if !s.is_empty() { ui.add(El { id: "foot".into(), rect: b, role: Role::Text, name: s, auto: "Foot", ..Default::default() }) }
        if let Some(f) = t.folder() && let Some(d) = places::drives().iter().find(|d| f.starts_with(&d.path) && d.total > 0) { let s = format!("{} free", core::size(d.free)); let w = measure(&s, font(12.0)).0; let b = Rect::new(r.right() - w - 20.0, r.y, w + 4.0, r.h); if b.x > r.x + r.w * 0.7 { ui.line(&s, b, font(12.0), p.text2); ui.note(&s, b) } }
    }
    fn colour_frame(&self) { let p = theme::palette(false); unsafe { let h = self.hwnd(); let dark = p.dark as i32; let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4); let v = p.frame.colorref(); let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, (&raw const v).cast(), 4); } self.redraw() }

    // ---------- tabs and going places ----------

    pub fn open_tab(self: &Rc<Self>, p: Place, front: bool) -> Rc<Tab> { let t = Tab::new(p); let at = { let l = self.tabs.borrow(); self.active().and_then(|a| l.iter().position(|x| x.id == a.id)).map_or(l.len(), |i| i + 1) }; self.tabs.borrow_mut().insert(at, t.clone()); if front { self.activate(&t) } self.redraw(); t }
    pub fn activate(self: &Rc<Self>, t: &Rc<Tab>) { let was = self.active(); if was.as_ref().is_some_and(|a| a.id == t.id) { return } self.stop_renaming(true); if let Some(a) = was { a.rest() } *self.active.borrow_mut() = Some(t.clone()); self.moved(t); t.jump.set(true); t.load(self, t.count() > 0); self.take_focus() }
    /// A tab shows something else now.
    pub fn moved(self: &Rc<Self>, t: &Rc<Tab>) { if self.active().is_none_or(|a| a.id != t.id) { return } self.stop_renaming(false); let q = t.query.borrow().clone(); if let Some(s) = self.search.borrow().clone() && s.text() != q { s.set(&q) } let title = format!("{} - Starzline Files", t.place().name()); let _ = unsafe { SetWindowTextW(self.hwnd(), &windows::core::HSTRING::from(title)) }; self.redraw() }
    pub fn close_tab(self: &Rc<Self>, t: &Rc<Tab>) {
        let i = { let l = self.tabs.borrow(); l.iter().position(|x| x.id == t.id) }; let Some(i) = i else { return }; if self.tabs.borrow().len() == 1 { let _ = unsafe { PostMessageW(Some(self.hwnd()), WM_CLOSE, WPARAM(0), LPARAM(0)) }; return } self.closed.borrow_mut().push(t.place()); t.rest(); self.tabs.borrow_mut().remove(i);
        if self.active().is_some_and(|a| a.id == t.id) { let next = { let l = self.tabs.borrow(); l[i.min(l.len() - 1)].clone() }; self.activate(&next) } self.redraw()
    }
    pub fn go(self: &Rc<Self>, p: Place) { if let Some(t) = self.active() { self.take_focus(); t.go(self, p) } }
    fn step(self: &Rc<Self>, ahead: bool) { if let Some(t) = self.active() { t.step(self, ahead) } }
    fn up(self: &Rc<Self>) { if let Some(p) = self.active().and_then(|t| t.up()) { self.go(p) } }
    pub fn reload(self: &Rc<Self>) { if let Some(t) = self.active() { let k = t.count() > 0; t.load(self, k) } }
    fn next_tab(self: &Rc<Self>, back: bool) { let l = self.tabs.borrow().clone(); let i = self.active().and_then(|a| l.iter().position(|x| x.id == a.id)).unwrap_or(0); let n = l.len(); if n > 1 { self.activate(&l[(i + if back { n - 1 } else { 1 }) % n]) } }
    fn end_search(self: &Rc<Self>) { if let Some(s) = self.search.borrow().clone() { s.set("") } if let Some(t) = self.active() { t.look_for(self, "") } self.take_focus() }
    fn edit_address(self: &Rc<Self>, on: bool) { if self.editing.replace(on) == on { return } if on && let (Some(a), Some(t)) = (self.address.borrow().clone(), self.active()) { a.set(&t.folder().map_or(String::new(), |f| f.to_string_lossy().into_owned())); exec::post(move || a.select_all()) } self.redraw() }
    /// Goes to an address someone typed.
    fn go_to(self: &Rc<Self>, s: &str) {
        let s = expand(s.trim()); if s.is_empty() { return self.go(Place::Home) } let w = self.clone(); exec::spawn(async move { let Some((a, there)) = exec::background(move || { let a = app::meaning(&s); let there = if let app::Ask::Folder(Some(p)) = &a { p.is_dir() } else { true }; (a, there) }).await else { return };
            match a { app::Ask::Folder(None) => w.go(Place::Home), app::Ask::Folder(Some(p)) if there => w.go(Place::Folder(p)), app::Ask::Folder(Some(p)) => w.toast(&format!("There's no folder at {}", p.display())), app::Ask::Pick(p) => { if let (Some(d), Some(t)) = (p.parent(), w.active()) { w.go(Place::Folder(d.into())); t.pick_when_there(vec![p.clone()]) } } app::Ask::Other(s) => { shell::explorer(&s); } } })
    }
    pub fn sort_by(&self, key: &'static str) { settings::change("sort", |s| if s.sort == key { s.down = !s.down } else { s.sort = key.into(); s.down = matches!(key, "time" | "size") }) }
    fn flip_view(&self) { settings::change("view", |s| s.view = if s.view == "grid" { "list" } else { "grid" }.into()); if let Some(t) = self.active() { t.jump.set(true); t.reveal.set(t.cursor.get()) } }
    pub fn hear(self: &Rc<Self>, e: &Event) { match e { Event::Theme => { self.colour_frame(); popup::redraw_all() } Event::Setting(k) if k == "sort" || k == "hidden" => for t in self.tabs.borrow().clone() { t.reorder() }, _ => {} } self.redraw() }
    /// The folder on screen has been read.
    pub fn listed(self: &Rc<Self>, t: &Rc<Tab>) { self.redraw(); if self.active().is_none_or(|a| a.id != t.id) { return } let Some(p) = self.then_rename.borrow().clone() else { return }; if t.chosen().first().is_some_and(|e| crate::list::same(&e.path, &p)) { self.then_rename.borrow_mut().take(); self.start_renaming() } }

    // ---------- the mouse ----------

    fn wheel(self: &Rc<Self>, by: f32) { let mut p = POINT::default(); let s = self.surface(); unsafe { let _ = GetCursorPos(&mut p); let _ = ScreenToClient(s.hwnd(), &mut p); } let x = p.x as f32 / s.scale(); if x >= 0.0 && x < self.side_wide() { self.side_scroll.set((self.side_scroll.get() - by * 64.0).max(0.0)) } else if let Some(t) = self.active() { t.scroll.set((t.scroll.get() - by * 100.0).clamp(0.0, self.shape.get().most())) } self.redraw() }
    fn in_list(&self, x: f32, y: f32) -> (f32, f32) { let b = self.shape.get().body; (x - b.x, y - b.y + self.seen_scroll.get()) }
    pub fn press_space(self: &Rc<Self>) { self.by_keys.set(false); self.take_focus(); let Some(t) = self.active() else { return }; let before = if ctrl() { t.picks() } else { t.pick_none(); Default::default() }; let (x, y) = self.at.get(); *self.hold.borrow_mut() = Some(Hold::Band { from: self.in_list(x, y), before }); self.redraw() }
    pub fn press_file(self: &Rc<Self>, n: usize, words: Rect) {
        self.by_keys.set(false); self.take_focus(); let Some(t) = self.active() else { return }; let (x, y) = self.at.get(); let was = t.is_picked(n); self.was_picked.set(was); let before = if ctrl() { t.picks() } else { Default::default() }; if shift() { t.pick_to(n, ctrl()) } else if ctrl() { t.toggle(n) } else if !was { t.pick_only(n) } else { t.cursor.set(Some(n)) }
        *self.hold.borrow_mut() = Some(if was || words.has(x, y) { Hold::Files { from: (x, y) } } else { Hold::Band { from: self.in_list(x, y), before } }); self.redraw()
    }
    /// Letting go on one of several picked files, without having dragged, means just that one.
    pub fn release_file(&self, n: usize) { if self.dragged.get() || ctrl() || shift() { return } if let Some(t) = self.active() { t.pick_only(n); self.redraw() } }
    pub fn press_bar(self: &Rc<Self>, track: Rect, at: f32, tall: f32) { let y = self.at.get().1; let on = y >= at && y < at + tall; *self.hold.borrow_mut() = Some(Hold::Bar { grab: if on { y - at } else { tall / 2.0 }, track, tall }); if !on { self.dragging(self.at.get().0, y, false) } self.redraw() }
    fn dragging(self: &Rc<Self>, x: f32, y: f32, done: bool) {
        let Some(t) = self.active() else { return }; let s = self.shape.get(); let far = |a: (f32, f32), b: (f32, f32), d: f32| (a.0 - b.0).abs() > d || (a.1 - b.1).abs() > d; let mut out = false;
        if !done { match &mut *self.hold.borrow_mut() {
            Some(Hold::Bar { grab, track, tall }) => { t.scroll.set(((y - *grab - track.y) / (track.h - *tall).max(1.0) * s.most()).clamp(0.0, s.most())); t.jump.set(true) }
            Some(Hold::Band { from, before }) => { let to = self.in_list(x, y); if self.band.get().is_some() || far(*from, to, 5.0) { let r = Rect::new(from.0.min(to.0), from.1.min(to.1), (from.0 - to.0).abs(), (from.1 - to.1).abs()); self.band.set(Some(r)); self.dragged.set(true); t.pick_these(&s.touching(r), before); if y > s.body.bottom() - 12.0 { t.scroll.set((t.scroll.get() + 24.0).min(s.most())) } else if y < s.body.y + 12.0 { t.scroll.set((t.scroll.get() - 24.0).max(0.0)) } } }
            Some(Hold::Files { from }) => out = far(*from, (x, y), 5.0),
            Some(Hold::Tab { id, grab, start, x: now, moved }) => if *moved || (x - *start).abs() > 5.0 { *moved = true; let r = self.strip.get(); let w = self.wide_tab.get(); *now = (x - *grab).clamp(r.x, (r.right() - w).max(r.x)); let mut l = self.tabs.borrow_mut(); let to = (((*now - r.x + w / 2.0) / (w + 3.0)) as usize).min(l.len() - 1); if let Some(i) = l.iter().position(|t| t.id == *id) && i != to { let t = l.remove(i); l.insert(to, t) } },
            None => return,
        } }
        if out { self.dragged.set(true); *self.hold.borrow_mut() = None; let _ = unsafe { ReleaseCapture() }; let (h, l) = (self.hwnd(), t.paths()); exec::post(move || drop::drag(h, &l)) } if done { *self.hold.borrow_mut() = None; self.band.set(None); let me = self.clone(); exec::post(move || me.dragged.set(false)) } self.redraw()
    }
    /// The folder a drop at this spot on the screen would go to, which lights up.
    pub fn drop_place(&self, x: i32, y: i32) -> Option<PathBuf> { let mut p = POINT { x, y }; let s = self.surface(); let _ = unsafe { ScreenToClient(s.hwnd(), &mut p) }; let (x, y) = (p.x as f32 / s.scale(), p.y as f32 / s.scale()); let hit = self.drops.borrow().iter().rev().find(|d| d.0.has(x, y)).cloned(); let lit = hit.as_ref().map(|h| h.0); if self.drop_lit.replace(lit) != lit { self.redraw() } hit.map(|h| h.1) }
    pub fn drop_nowhere(&self) { if self.drop_lit.take().is_some() { self.redraw() } }

    // ---------- doing things to files ----------

    pub fn open_nth(self: &Rc<Self>, n: usize, aside: bool) { if let Some(e) = self.active().and_then(|t| t.entry(n)) { self.open(e, aside) } }
    fn open(self: &Rc<Self>, e: Entry, aside: bool) { let w = self.clone(); exec::post(move || { let to = if e.dir { Some(e.path.clone()) } else if e.ending() == "lnk" { shell::shortcut(&e.path) } else { None }; match to { Some(p) if aside => { w.open_tab(Place::Folder(p), false); } Some(p) => w.go(Place::Folder(p)), None => if !shell::open(w.hwnd(), &e.path) { w.toast(&format!("Windows couldn't open {}", e.name)) } } }) }
    fn open_picked(self: &Rc<Self>, aside: bool) { let l = self.active().map(|t| t.chosen()).unwrap_or_default(); if l.len() > 15 { return self.toast("That's a lot to open at once. Pick 15 or fewer.") } let many = l.len() > 1; for e in l { let a = aside || many && e.dir; self.open(e, a) } }
    /// Hands a job to Windows, then shows what came of it.
    pub fn act(self: &Rc<Self>, j: Job) { self.act_then(j, |_| {}) }
    fn act_then(self: &Rc<Self>, j: Job, after: impl FnOnce(&Rc<Self>) + 'static) {
        let w = self.clone(); let said = match &j { Job::Delete { what, forever: false } => Some(if let [p] = &**what { format!("{} is in the Recycle Bin. Ctrl+Z puts it back.", folder_name(p)) } else { format!("{} are in the Recycle Bin. Ctrl+Z puts them back.", core::items(what.len())) }), _ => None }; let fresh = matches!(j, Job::NewFolder { .. } | Job::NewFile { .. }); self.working.set(self.working.get() + 1); self.redraw();
        exec::spawn(async move {
            let r = ops::run(w.hwnd(), j).await; w.working.set(w.working.get() - 1); if !w.surface().alive() { return } if w.leaving.get() && w.working.get() == 0 { let _ = unsafe { PostMessageW(Some(w.hwnd()), WM_CLOSE, WPARAM(0), LPARAM(0)) }; return } match r {
                Ok(d) => { if let Some(s) = said.filter(|_| d.undo.is_some()) { w.toast(&s) } if let Some(u) = d.undo { app::remember(u) } if let Some(t) = w.active() { if !d.made.is_empty() { if fresh { *w.then_rename.borrow_mut() = d.made.first().cloned() } t.pick_when_there(d.made) } t.load(&w, true) } after(&w) }
                Err(e) => { w.toast(&e); w.reload() }
            } places::look(); w.redraw()
        })
    }
    fn copy(&self, cut: bool) { let l = self.active().map(|t| t.paths()).unwrap_or_default(); if l.is_empty() { return } if clip::put(&l, cut) { self.redraw() } else { self.toast("Windows couldn't copy that. Try again.") } }
    fn paste(self: &Rc<Self>, to: Option<PathBuf>) { let Some(to) = to.or_else(|| self.active().and_then(|t| t.folder())) else { return }; match clip::take() { Some((what, true)) => self.act_then(Job::Move { what, to }, |_| clip::used_up()), Some((what, false)) => self.act(Job::Copy { what, to }), None => if clip::has() { self.toast("What was copied isn't a file on this PC, so it can't be pasted here.") } } }
    fn delete(self: &Rc<Self>, forever: bool) { let what = self.active().map(|t| t.paths()).unwrap_or_default(); if !what.is_empty() { self.act(Job::Delete { what, forever }) } }
    /// What's still being done counts as the last thing, so give it a moment to finish and be the one undone.
    fn undo(self: &Rc<Self>) { self.undo_when_free(30) }
    fn undo_when_free(self: &Rc<Self>, tries: u32) { if self.working.get() > 0 && tries > 0 { let w = self.clone(); exec::after(100, move || w.undo_when_free(tries - 1)); return } match app::undo_last() { Some(u) => { let what = u.what; self.act_then(u.job, move |w| w.toast(&format!("The {what} was undone."))) } None => self.toast("There's nothing to undo.") } }
    pub fn new_item(self: &Rc<Self>, folder: bool) { let Some(at) = self.active().and_then(|t| t.folder()) else { return }; self.act(if folder { Job::NewFolder { at, name: "New folder".into() } } else { Job::NewFile { at, name: "New text file.txt".into() } }) }

    fn start_renaming(self: &Rc<Self>) {
        self.stop_renaming(true); let Some(t) = self.active() else { return }; let e = t.cursor.get().filter(|c| t.is_picked(*c)).and_then(|c| t.entry(c)).or_else(|| t.chosen().into_iter().next()); let Some(e) = e else { return }; let Some(b) = Edit::new(self.hwnd(), "New name", 13.0, false) else { return }; b.set(&e.name);
        let (x, y) = (self.me.clone(), self.me.clone()); *b.on_key.borrow_mut() = Some(Rc::new(move |k| { let Some(w) = x.upgrade() else { return false }; match VIRTUAL_KEY(k) { VK_RETURN | VK_TAB => { w.stop_renaming(true); true } VK_ESCAPE => { w.stop_renaming(false); true } _ => false } })); *b.on_focus.borrow_mut() = Some(Rc::new(move |on| if !on && let Some(w) = y.upgrade() { exec::post(move || w.stop_renaming(true)) }));
        *self.renaming.borrow_mut() = Some((e.path.clone(), b.clone())); if let Some(c) = t.cursor.get() { t.reveal.set(Some(c)) } self.redraw(); let _ = unsafe { UpdateWindow(self.hwnd()) }; let n = e.name.encode_utf16().count(); let stem = if e.dir { n } else { e.name.rfind('.').filter(|i| *i > 0).map_or(n, |i| e.name[..i].encode_utf16().count()) }; b.focus(); b.select(0, stem)
    }
    /// `save` uses the new name; otherwise the old one stays.
    fn stop_renaming(self: &Rc<Self>, save: bool) {
        let Some((path, b)) = self.renaming.borrow_mut().take() else { return }; let name = b.text(); let mine = b.focused(); b.show(false); exec::post(move || std::mem::drop(b)); if mine { self.take_focus() } self.redraw(); let old = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(); let name = name.trim_end_matches([' ', '.']).trim_start().to_string(); if !save || name == old { return }
        match ops::bad_name(&name) { Some(w) => self.toast(w), None => self.act(Job::Rename { what: path, name }) }
    }

    // ---------- menus ----------

    fn under(self: &Rc<Self>, id: &str, l: Vec<Item>) { let s = self.surface(); if let Some(e) = s.el(id) { menus::show(s.hwnd(), false, if id == "Menu" { popup::Place::Right } else { popup::Place::Left }, s.to_screen(e.rect), (s.hwnd(), id), l); } }
    fn does(self: &Rc<Self>, icon: &'static str, text: &str, keys: &str, f: impl Fn(&Rc<Window>) + 'static) -> Item { let w = self.clone(); item(icon, text, keys, move || f(&w)) }
    pub fn file_menu(self: &Rc<Self>, n: usize) {
        let Some(t) = self.active() else { return }; self.by_keys.set(false); if !t.is_picked(n) { t.pick_only(n); self.redraw() } self.picked_menu(false)
    }
    /// `by_key` puts it by the file rather than by the mouse.
    fn picked_menu(self: &Rc<Self>, by_key: bool) {
        let Some(t) = self.active() else { return }; let l = t.chosen(); let Some(e) = l.first().cloned() else { return self.space_menu() }; let one = l.len() == 1; let mut m = vec![self.does(if e.dir { "folder-open" } else { "external-link" }, "Open", "Enter", |w| w.open_picked(false))]; if l.iter().all(|e| e.dir) { m.push(self.does("plus", "Open in new tab", "Ctrl+Enter", |w| w.open_picked(true))) }
        if one && !e.dir { let p = e.path.clone(); m.push(self.does("app-window", "Open with\u{2026}", "", move |w| shell::open_with(w.hwnd(), &p))) } if t.searching() && one { let p = e.path.clone(); m.push(self.does("folder", "Show where it is", "", move |w| if let (Some(d), Some(t)) = (p.parent(), w.active()) { w.go(Place::Folder(d.into())); t.pick_when_there(vec![p.clone()]) })) } m.push(line());
        m.push(self.does("scissors", "Cut", "Ctrl+X", |w| w.copy(true))); m.push(self.does("copy", "Copy", "Ctrl+C", |w| w.copy(false))); if one && e.dir && clip::has() { let p = e.path.clone(); m.push(self.does("clipboard", "Paste into this folder", "", move |w| w.paste(Some(p.clone())))) } let all: Vec<String> = l.iter().map(|e| e.path.to_string_lossy().into_owned()).collect(); m.push(self.does("clipboard", if one { "Copy address" } else { "Copy addresses" }, "Ctrl+Shift+C", move |_| copy_text(&all.join("\r\n")))); m.push(line());
        if one { m.push(self.does("pencil", "Rename", "F2", |w| w.start_renaming())) } m.push(self.does("trash-2", "Delete", "Delete", |w| w.delete(false))); m.push(line()); if one && e.dir { let p = e.path.to_string_lossy().into_owned(); let on = settings::cur().pins.contains(&p); m.push(self.does(if on { "pin-off" } else { "pin" }, if on { "Unpin from the side" } else { "Pin to the side" }, "", move |_| { let p = p.clone(); settings::change("pins", move |s| if on { s.pins.retain(|x| *x != p) } else { s.pins.push(p) }) })) }
        let paths: Vec<PathBuf> = l.into_iter().map(|e| e.path).collect(); let more = paths.clone(); m.push(self.does("info", "Properties", "Alt+Enter", move |w| shell::properties(w.hwnd(), &paths))); m.push(self.does("list", "More options\u{2026}", "", move |w| { let me = w.clone(); shell::windows_menu(w.hwnd(), &more, move || me.reload()) }));
        let id = t.cursor.get().map(|n| format!("file{n}")).filter(|i| by_key && self.surface().el(i).is_some()); match id { Some(i) => self.under(&i, m), None => { menus::at_mouse(self.hwnd(), false, m); } }
    }
    pub fn space_menu(self: &Rc<Self>) {
        let Some(f) = self.active().and_then(|t| t.folder()) else { return }; let mut m = vec![self.does("folder-plus", "New folder", "Ctrl+Shift+N", |w| w.new_item(true)), self.does("file-text", "New text file", "", |w| w.new_item(false)), line(), self.does("clipboard", "Paste", "Ctrl+V", |w| w.paste(None)).off_if(!clip::has())]; if let Some(u) = app::undo_name() { m.push(self.does("undo", &format!("Undo {u}"), "Ctrl+Z", |w| w.undo())) } m.push(line()); m.push(self.sort_menu()); m.push(self.does("rotate-cw", "Refresh", "F5", |w| w.reload())); m.push(line());
        let (a, b, c) = (f.clone(), f.clone(), f); m.push(self.does("terminal", "Open in Terminal", "", move |w| shell::terminal(w.hwnd(), &a))); m.push(self.does("external-link", "Open in File Explorer", "", move |_| { shell::explorer(&b.to_string_lossy()); })); m.push(self.does("info", "Properties", "", move |w| shell::properties(w.hwnd(), std::slice::from_ref(&c)))); menus::at_mouse(self.hwnd(), false, m);
    }
    fn sort_menu(self: &Rc<Self>) -> Item { let (now, down) = { let s = settings::cur(); (s.sort.clone(), s.down) }; let mut l: Vec<Item> = [("name", "Name"), ("time", "Changed"), ("kind", "Kind"), ("size", "Size")].into_iter().map(|(k, n)| item(if now == k { "check" } else { "" }, n, "", move || settings::change("sort", |s| s.sort = k.into()))).collect(); l.push(line()); for (d, n) in [(false, "Smallest, oldest or A first"), (true, "Largest, newest or Z first")] { l.push(item(if down == d { "check" } else { "" }, n, "", move || settings::change("sort", |s| s.down = d))) } Item { text: "Sort by".into(), icon: "sliders-horizontal", sub: l, ..Default::default() } }
    fn tab_menu(self: &Rc<Self>, t: &Rc<Tab>) { let (a, b, c) = (t.clone(), t.clone(), t.clone()); let one = self.tabs.borrow().len() < 2; let l = vec![self.does("plus", "New tab", "Ctrl+T", |w| { w.open_tab(Place::Home, true); }), self.does("copy", "Duplicate", "", move |w| { w.open_tab(a.place(), true); }), line(), self.does("x", "Close tab", "Ctrl+W", move |w| w.close_tab(&b)), self.does("", "Close the others", "", move |w| for t in w.tabs.borrow().clone() { if t.id != c.id { w.close_tab(&t) } }).off_if(one), self.does("history", "Reopen closed tab", "Ctrl+Shift+T", |w| w.reopen()).off_if(self.closed.borrow().is_empty())]; menus::at_mouse(self.hwnd(), false, l); }
    fn reopen(self: &Rc<Self>) { let p = self.closed.borrow_mut().pop(); if let Some(p) = p { self.open_tab(p, true); } }
    fn main_menu(self: &Rc<Self>) {
        let s = settings::cur().clone(); let tick = |on: bool| if on { "check" } else { "" }; let look = [("system", "Match Windows"), ("dark", "Black"), ("blue", "Dark blue"), ("light", "Light")].into_iter().map(|(k, n)| item(tick(s.theme == k), n, "", move || settings::change("theme", |s| s.theme = k.into()))).collect(); let colour = [("capella", "Gold"), ("arcturus", "Orange"), ("antares", "Red"), ("spica", "Violet"), ("rigel", "Blue"), ("vega", "Sky blue"), ("sirius", "Silver")].into_iter().map(|(k, n)| item(tick(s.accent == k), n, "", move || settings::change("accent", |s| s.accent = k.into()))).collect(); let on = default::is_on(default::CLASSES);
        let mut l = vec![self.does("plus", "New tab", "Ctrl+T", |w| { w.open_tab(Place::Home, true); }), self.does("app-window", "New window", "Ctrl+N", |_| { app::open_window(Place::Home); }), line()]; if let Some(u) = app::undo_name() { l.push(self.does("undo", &format!("Undo {u}"), "Ctrl+Z", |w| w.undo())); l.push(line()) } l.push(self.sort_menu());
        l.push(item(tick(s.hidden), "Show hidden files", "", || settings::change("hidden", |s| s.hidden = !s.hidden))); l.push(item(tick(s.endings), "Show file endings, like .pdf", "", || settings::change("endings", |s| s.endings = !s.endings))); l.push(line()); l.push(Item { text: "Look".into(), icon: "moon", sub: look, ..Default::default() }); l.push(Item { text: "Colour".into(), icon: "palette", sub: colour, ..Default::default() }); l.push(line());
        l.push(self.does(tick(on), "Open folders with Starzline Files", "", move |w| if !ops::testing() { match if on { default::turn_off(default::CLASSES) } else { default::turn_on(default::CLASSES) } { Ok(()) => w.toast(if on { "Folders open in File Explorer again." } else { "Folders now open here." }), Err(e) => w.toast(&e) } })); self.under("Menu", l)
    }

    // ---------- the keyboard ----------

    pub fn key(self: &Rc<Self>, k: u16) -> bool {
        let (c, s, a) = (ctrl(), shift(), alt()); let v = VIRTUAL_KEY(k); let Some(t) = self.active() else { return false };
        match (v, c, s, a) {
            (VK_T, true, false, false) => { self.open_tab(Place::Home, true); } (VK_T, true, true, false) => self.reopen(), (VK_W | VK_F4, true, false, false) => self.close_tab(&t), (VK_N, true, false, false) => { app::open_window(Place::Home); } (VK_N, true, true, false) => self.new_item(true), (VK_TAB, true, _, false) => self.next_tab(s),
            (VK_L, true, false, false) | (VK_D, false, false, true) => if let Some(e) = self.address.borrow().clone() { e.focus() }, (VK_F | VK_E, true, false, false) | (VK_F3, false, false, false) => if let Some(e) = self.search.borrow().clone() { e.focus(); e.select_all() },
            (VK_F5, ..) | (VK_R, true, false, false) => self.reload(), (VK_LEFT, false, false, true) | (VK_BROWSER_BACK, ..) => self.step(false), (VK_RIGHT, false, false, true) | (VK_BROWSER_FORWARD, ..) => self.step(true), (VK_UP, false, false, true) => self.up(), (_, true, false, false) if (0x31..=0x39).contains(&k) => { let l = self.tabs.borrow().clone(); let i = if k == 0x39 { l.len() - 1 } else { (k - 0x31) as usize }; if let Some(t) = l.get(i) { self.activate(t) } }
            _ => return if input::focused().is_some() { false } else { self.list_key(&t, v, c, s, a) },
        } true
    }
    /// Keys that mean something to the files, when nobody is typing in a box.
    fn list_key(self: &Rc<Self>, t: &Rc<Tab>, v: VIRTUAL_KEY, c: bool, s: bool, a: bool) -> bool {
        let sf = self.surface(); if v == VK_TAB { if !sf.step_focus(s) { sf.set_focus(None, false) } return true } if matches!(v, VK_RETURN | VK_SPACE) && !a && sf.focused().is_some() { return sf.press_focused() } let n = t.count(); let g = self.shape.get(); let cols = g.cols.max(1); let page = ((g.body.h / g.cell.1.max(1.0)).floor() as usize).max(1) * cols; let at = t.cursor.get();
        let go = |to: usize| { let to = to.min(n.saturating_sub(1)); self.by_keys.set(true); if n == 0 { return } if s { t.pick_to(to, false) } else if c { t.cursor.set(Some(to)) } else { t.pick_only(to) } t.reveal.set(Some(to)); self.redraw() };
        match v {
            VK_DOWN => go(at.map_or(0, |i| if i + cols < n { i + cols } else if i / cols < (n - 1) / cols { n - 1 } else { i })), VK_UP => go(at.map_or(0, |i| if i >= cols { i - cols } else { i })), VK_RIGHT if cols > 1 => go(at.map_or(0, |i| i + 1)), VK_LEFT if cols > 1 => go(at.map_or(0, |i| i.saturating_sub(1))), VK_HOME => go(0), VK_END => go(n.saturating_sub(1)), VK_NEXT => go(at.map_or(0, |i| i + page)), VK_PRIOR => go(at.map_or(0, |i| i.saturating_sub(page))),
            VK_RETURN if a => { let l = t.paths(); if !l.is_empty() { shell::properties(self.hwnd(), &l) } } VK_RETURN => self.open_picked(c), VK_BACK => self.step(false), VK_DELETE => self.delete(s), VK_F2 => self.start_renaming(), VK_A if c => { t.pick_all(); self.redraw() } VK_C if c && s => { let l = t.paths(); if !l.is_empty() { copy_text(&l.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("\r\n")) } } VK_C if c => self.copy(false), VK_X if c => self.copy(true), VK_V if c => self.paste(None), VK_Z if c => self.undo(),
            VK_SPACE if c => if let Some(i) = at { t.toggle(i); self.redraw() }, VK_APPS => self.picked_menu(true), VK_F10 if s => self.picked_menu(true), VK_ESCAPE => { if t.searching() { self.end_search() } else { t.pick_none(); if !clip::cut().is_empty() { clip::used_up() } self.redraw() } } _ => return false,
        } true
    }
    /// Typing a name jumps to it.
    fn typed(self: &Rc<Self>, ch: char) {
        let Some(t) = self.active() else { return }; if ch.is_control() || ctrl() || alt() { return } let mut b = self.typed.borrow_mut(); let again = b.1.is_some_and(|i| i.elapsed().as_millis() < 900); if !again { b.0.clear() } if ch == ' ' && b.0.is_empty() { return } b.0.push(ch); b.1 = Some(Instant::now()); let first = b.0.chars().next().unwrap_or(ch); let repeat = b.0.chars().all(|c| c == first); let hit = if repeat { t.starts_with(&first.to_string(), true) } else { t.starts_with(&b.0, false) }; if let Some(n) = hit { self.by_keys.set(true); t.pick_only(n); t.reveal.set(Some(n)); self.redraw() }
    }

    // ---------- what Windows tells the window ----------

    fn save_place(&self) {
        if !self.ready.get() || self.minimized() { return } let h = self.hwnd(); let max = self.maximized(); let mut r = RECT::default(); unsafe { if max { let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() }; let _ = GetWindowPlacement(h, &mut p); r = p.rcNormalPosition } else { let _ = GetWindowRect(h, &mut r); } } let k = unsafe { GetDpiForSystem() } as f64 / 96.0;
        let v = vec![r.left as f64 / k, r.top as f64 / k, (r.right - r.left) as f64 / k, (r.bottom - r.top) as f64 / k, max as i32 as f64]; if settings::cur().window.as_ref() != Some(&v) { settings::change("window", |s| s.window = Some(v)) }
    }
    fn message(self: &Rc<Self>, h: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> { unsafe {
        if self.surface.borrow().is_none() && m != WM_NCCALCSIZE && m != WM_GETMINMAXINFO { return None } // still being made
        let point = |l: LPARAM| { let mut p = POINT { x: (l.0 & 0xFFFF) as i16 as i32, y: ((l.0 >> 16) & 0xFFFF) as i16 as i32 }; let _ = ScreenToClient(h, &mut p); let k = self.surface().scale(); (p.x as f32 / k, p.y as f32 / k) }; if let Some(r) = shell::menu_message(m, w, l) { return Some(r) }
        match m {
            // keep Windows' own invisible edges for resizing, but draw over the title bar
            WM_NCCALCSIZE if w.0 != 0 => { let p = &mut *(l.0 as *mut NCCALCSIZE_PARAMS); let top = p.rgrc[0].top; DefWindowProcW(h, m, w, l); p.rgrc[0].top = top; if IsZoomed(h).as_bool() { let d = GetDpiForWindow(h); p.rgrc[0].top += GetSystemMetricsForDpi(SM_CYSIZEFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d); super::surface::spare_hidden_taskbar(&mut p.rgrc[0]) } Some(LRESULT(0)) }
            WM_NCHITTEST => { let d = DefWindowProcW(h, m, w, l); if d.0 != HTCLIENT as isize { return Some(d) } let (x, y) = point(l); let s = self.surface(); let wide = s.size().0; if y < 5.0 && !self.maximized() { return Some(LRESULT(if x < 10.0 { HTTOPLEFT } else if x > wide - 10.0 { HTTOPRIGHT } else { HTTOP } as isize)) } Some(LRESULT(match s.hit(x, y) { Some(e) if e.id == "max" => HTMAXBUTTON, Some(_) => HTCLIENT, None if y < TABS => HTCAPTION, None => HTCLIENT } as isize)) }
            WM_NCMOUSEMOVE => { let over = w.0 as u32 == HTMAXBUTTON; self.surface().set_hot(over.then(|| "max".into())); let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 }); over.then_some(LRESULT(0)) }
            WM_NCMOUSELEAVE => { if self.surface().hot().as_deref() == Some("max") { self.surface().set_hot(None) } None }
            WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN => { popup::pressed_in(h); (w.0 as u32 == HTMAXBUTTON).then_some(LRESULT(0)) } WM_NCLBUTTONUP if w.0 as u32 == HTMAXBUTTON => { let _ = ShowWindow(h, if self.maximized() { SW_RESTORE } else { SW_MAXIMIZE }); Some(LRESULT(0)) }
            WM_XBUTTONUP => { self.step((w.0 >> 16) & 0xFFFF == 2); Some(LRESULT(1)) } WM_CHAR => { if let Some(c) = char::from_u32(w.0 as u32) { self.typed(c) } Some(LRESULT(0)) } WM_DEVICECHANGE => { exec::after(500, places::look); None }
            WM_GETMINMAXINFO => { let i = &mut *(l.0 as *mut MINMAXINFO); let k = self.surface.borrow().as_ref().map_or(1.0, |s| s.scale()); i.ptMinTrackSize = POINT { x: (520.0 * k) as i32, y: (340.0 * k) as i32 }; Some(LRESULT(0)) }
            WM_SIZE => { if w.0 as u32 == SIZE_MINIMIZED { exec::after(1500, app::resting); } else { self.redraw(); self.save_place(); let _ = UpdateWindow(h); } Some(LRESULT(0)) } WM_MOVE => { self.save_place(); None }
            WM_DPICHANGED => { let r = &*(l.0 as *const RECT); let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE); Some(LRESULT(0)) } WM_SETTINGCHANGE => { theme::system_changed(); None }
            WM_ACTIVATE => { if w.0 & 0xFFFF == 0 { self.last_focus.set(GetFocus()); popup::hide_tip(); return None } app::used(self); let f = self.last_focus.get(); let _ = SetFocus(Some(if IsWindow(Some(f)).as_bool() && IsWindowVisible(f).as_bool() { f } else { h })); Some(LRESULT(0)) }
            // closing now would stop a copy halfway
            WM_CLOSE if self.working.get() > 0 => { self.leaving.set(true); self.toast("Still working on your files. This closes by itself when that's done."); Some(LRESULT(0)) }
            WM_DESTROY => { drop::refuse(h); for t in self.tabs.borrow().iter() { t.rest() } self.renaming.borrow_mut().take(); app::closed(self); None } _ => None,
        }
    } }
}
fn copy_text(s: &str) { if ops::testing() { return core::paths::log(format!("copied text {s}")) } input::copy(s) }
/// %APPDATA% and the like, as in File Explorer.
pub fn expand(s: &str) -> String { let mut o = String::new(); let mut rest = s; while let Some(a) = rest.find('%') { let Some(b) = rest[a + 1..].find('%') else { break }; let name = &rest[a + 1..a + 1 + b]; match std::env::var(name) { Ok(v) if !name.is_empty() => { o += &rest[..a]; o += &v; rest = &rest[a + b + 2..] } _ => { o += &rest[..a + 1]; rest = &rest[a + 1..] } } } o + rest }
/// Where the window was last time, if that's still on a screen.
fn place() -> ((i32, i32, i32, i32), bool) { unsafe {
    let k = GetDpiForSystem() as f64 / 96.0; let mut a = RECT::default(); let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&raw mut a).cast()), Default::default()); let (w, h) = (((1120.0 * k) as i32).min(a.right - a.left), ((720.0 * k) as i32).min(a.bottom - a.top)); let mut r = (a.left + (a.right - a.left - w) / 2, a.top + (a.bottom - a.top - h) / 2, w, h); let mut max = false; let more = 28 * app::windows().len() as i32;
    if let Some(v) = settings::cur().window.as_ref().filter(|v| v.len() == 5) { let p = |i: usize| (v[i] * k).round() as i32; let b = (p(0), p(1), p(2), p(3)); let q = RECT { left: b.0 + 40, top: b.1 + 10, right: b.0 + b.2 - 40, bottom: b.1 + 50 }; if b.2 > 300 && b.3 > 200 && !MonitorFromRect(&q, MONITOR_DEFAULTTONULL).is_invalid() { r = b; max = v[4] != 0.0 } } r.0 += more; r.1 += more; (r, max)
} }

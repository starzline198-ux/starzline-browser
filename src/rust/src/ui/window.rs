//! One browser window: its layout, its tabs, and what each command does.
use super::address::Address;
use super::gfx::{Rect, font, layout, Align};
use super::popup::{self, Popup};
use super::split::Area;
use super::strip::Strip;
use super::surface::{El, Surface, Ui, act, button_width};
use super::theme::{self, Color};
use super::{dialogs, input, marks, menus};
use crate::core::{accounts, bookmarks, commands::{self, keys_for}, downloads, groups::{self, Group}, omnibox, paths::log, session::{self, Gone, SavedTab, SavedWindow}, settings, shell};
use crate::engine::{env, extensions, lifecycle, shield, tab::{Prompt, State, Tab}};
use crate::events::Event;
use crate::{app, exec};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Instant;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::{MARGINS};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Interface};

const CAPTION: f32 = 45.0;
#[derive(Clone)]
struct Notice { icon: &'static str, title: &'static str, text: String, button: &'static str, run: Rc<dyn Fn()>, engine: bool, tab: u32 }

pub struct Window {
    pub private: bool, /** Tells it apart from every other window of this run. */ pub id: u64, me: Weak<Window>, surface: RefCell<Option<Rc<Surface>>>,
    pub tabs: RefCell<Vec<Rc<Tab>>>, active: RefCell<Option<Rc<Tab>>>, /** What was closed in a private window. For the others it is kept in `session`. */ closed: RefCell<Vec<Gone>>, orphans: RefCell<Vec<Rc<Tab>>>,
    pub strip: Strip, pub address: Address, pub downloads_panel: RefCell<Option<Rc<Popup>>>, notice: RefCell<Option<Notice>>,
    full_by_page: Cell<bool>, full_by_person: Cell<bool>, before: Cell<Option<(WINDOWPLACEMENT, i32)>>, pub web_focus: Cell<bool>, last_focus: Cell<HWND>, closing: Cell<bool>, sure: Cell<bool>, /** What's below the toolbar beside the pages, where it was last put. */ areas: RefCell<Vec<(Area, Rect)>>, pub dragging_gap: Cell<bool>, ready: Cell<bool>,
    frame: Cell<Color>, frame_now: Cell<Color>, loading: Cell<Option<(bool, Instant)>>, /** The question being asked, and since when. */ prompted: RefCell<Option<(Weak<Prompt>, Instant)>>,
}

impl Window {
    pub fn create(private: bool, at: Option<(i32, i32, i32, i32)>) -> Option<Rc<Self>> {
        let frame = theme::palette(private).frame;
        let w = Rc::new_cyclic(|me| Self { private, id: session::number(), me: me.clone(), prompted: Default::default(), areas: Default::default(), dragging_gap: Default::default(), surface: Default::default(), tabs: Default::default(), active: Default::default(), closed: Default::default(), orphans: Default::default(), strip: Default::default(), address: Default::default(), downloads_panel: Default::default(), notice: Default::default(), full_by_page: Cell::new(false), full_by_person: Cell::new(false), before: Cell::new(None), web_focus: Cell::new(false), last_focus: Default::default(), closing: Cell::new(false), sure: Cell::new(false), ready: Cell::new(false), frame: Cell::new(frame), frame_now: Cell::new(frame), loading: Cell::new(None) });
        let ((x, y, cx, cy), max) = at.map_or_else(|| place(private), |r| (r, false)); let (a, b) = (w.me.clone(), w.me.clone());
        let hook = Box::new(move |h: HWND, m: u32, wp: WPARAM, lp: LPARAM| a.upgrade().and_then(|w| w.message(h, m, wp, lp)));
        let s = Surface::new(None, if private { "Starzline (Private)" } else { "Starzline" }, WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, Default::default(), (x, y, cx, cy), private, Some(hook), move |ui| if let Some(w) = b.upgrade() { w.draw(ui) })?; let h = s.hwnd();
        let me = w.me.clone(); *s.wheel.borrow_mut() = Some(Rc::new(move |y, by| if let Some(w) = me.upgrade() { w.strip.wheel(y, by, &w) })); let me = w.me.clone(); *s.drag.borrow_mut() = Some(Rc::new(move |x, y, done| if let Some(w) = me.upgrade() { if !w.dragging_gap.get() { return w.strip.drag(&w, x, y, done) } if done { w.dragging_gap.set(false); session::changed() } else { w.drag_gap(x) } })); *w.surface.borrow_mut() = Some(s);
        unsafe {
            let m = MARGINS { cyTopHeight: 1, ..Default::default() }; let _ = DwmExtendFrameIntoClientArea(h, &m); crate::app::set_icons(h, private); let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        super::drop::accept(w.me.clone(), h); w.address.attach(&w); w.colour_frame(true); w.layout(); let _ = unsafe { ShowWindow(h, if max { SW_SHOWMAXIMIZED } else if at.is_some() { SW_SHOWNOACTIVATE } else { SW_SHOW }) }; w.ready.set(true); Some(w)
    }
    pub fn surface(&self) -> Rc<Surface> { self.surface.borrow().clone().expect("the window has been made") }
    pub fn hwnd(&self) -> HWND { self.surface.borrow().as_ref().map(|s| s.hwnd()).unwrap_or_default() }
    pub fn active(&self) -> Option<Rc<Tab>> { self.active.borrow().clone() }
    pub fn redraw(&self) { if let Some(s) = &*self.surface.borrow() { s.redraw() } }
    pub fn index(&self, t: &Tab) -> usize { self.tabs.borrow().iter().position(|x| x.id == t.id).unwrap_or(0) }
    pub fn minimized(&self) -> bool { unsafe { IsIconic(self.hwnd()).as_bool() } }
    pub fn maximized(&self) -> bool { unsafe { IsZoomed(self.hwnd()).as_bool() } }
    pub fn full(&self) -> bool { self.full_by_page.get() || self.full_by_person.get() }
    pub fn frame_colour(&self) -> Color { self.frame_now.get() }
    pub fn show_in_front(&self) { unsafe { if self.minimized() { let _ = ShowWindow(self.hwnd(), SW_RESTORE); } let _ = SetForegroundWindow(self.hwnd()); } }
    pub fn toast(&self, text: &str) { let s = self.surface(); popup::toast(s.hwnd(), self.private, s.to_screen(self.page()), text) }
    /// Takes the keyboard away from the page.
    pub fn take_focus(&self) { self.web_focus.set(false); unsafe { let _ = SetFocus(Some(self.hwnd())); } }

    // ---------- layout ----------

    fn rows(&self) -> (f32, f32) { let s = settings::cur(); let (a, b) = if s.density == "compact" { (38.0, 38.0) } else { (42.0, 44.0) }; (if s.tab_place == "side" { 0.0 } else { a }, b) }
    /// How far down the window can be taken hold of to move it.
    fn handle(&self) -> f32 { let (a, b) = self.rows(); if a > 0.0 { a } else { b } }
    /// Where the tabs are when they're down the side.
    pub fn side(&self) -> Option<Rect> { if self.full() || settings::cur().tab_place != "side" { return None } let h = self.surface().size().1; let t = self.top(); Some(Rect::new(0.0, t, if self.slim() { 52.0 } else { 236.0 }, (h - t).max(1.0))) }
    fn slim(&self) -> bool { settings::cur().side_slim || self.surface().size().0 < 700.0 }
    fn shows_marks(&self) -> bool { let Some(t) = self.active() else { return false }; let s = settings::cur(); let u = t.url.borrow(); (s.bookmark_bar == "always" || s.bookmark_bar == "newtab" && !self.private && (u.starts_with("starzline://newtab") || u.is_empty())) && !bookmarks::root().bar.kids().is_empty() }
    fn prompt(&self) -> Option<Rc<Prompt>> { self.active().and_then(|t| t.prompts.borrow().first().cloned()).or_else(|| if self.private { None } else { crate::update::notice() }) }
    /// Closing it was agreed to, downloads and all.
    pub fn let_go(&self) { self.sure.set(true) }
    fn top(&self) -> f32 { if self.full() { return 0.0 } let (a, b) = self.rows(); a + b + if self.shows_marks() { 36.0 } else { 0.0 } + if self.prompt().is_some() { 46.0 } else { 0.0 } }
    /// Where the page goes.
    pub fn page(&self) -> Rect { let (w, h) = self.surface().size(); let t = self.top(); let x = self.side().map_or(0.0, |s| s.w); Rect::new(x, t, (w - x).max(1.0), (h - t).max(1.0)) }
    /// Puts everything in its place after a change of size or of what's shown.
    pub fn layout(&self) {
        if self.surface.borrow().is_none() || self.minimized() { return } let s = self.surface(); s.extent.set(if self.notice.borrow().is_some() { None } else { Some(self.top()) }); let areas = self.areas(); *s.parts.borrow_mut() = areas.iter().map(|a| a.1).collect(); *self.areas.borrow_mut() = areas;
        for t in self.shown() { self.place_web_view(&t) } s.redraw();
    }
    // hidden tabs are placed when shown, so dragging the window edge only costs one page's layout
    pub fn place_web_view(&self, t: &Tab) { if let Some(c) = t.controller() { let s = self.surface(); let k = s.scale(); let r = self.place_of(t); let px = |v: f32| (v * k).round() as i32; let _ = unsafe { c.SetBounds(RECT { left: px(r.x), top: px(r.y), right: px(r.right()), bottom: px(r.bottom()) }) }; } }

    // ---------- drawing ----------

    fn draw(self: &Rc<Self>, ui: &mut Ui) {
        if ui.part > 0 { let a = self.areas.borrow().get(ui.part - 1).copied(); return match a { Some((Area::Side, _)) => self.draw_side(ui), Some((Area::Heads, r)) => self.draw_heads(ui, r), Some((Area::Gap, r)) => self.draw_gap(ui, r), None => {} } } if let Some(n) = self.notice.borrow().clone() { self.draw_notice(ui, &n) } if self.full() { return } let p = ui.p; let (tab_h, tool_h) = self.rows(); let wide = ui.w; let c = self.frame.get(); let g = |ui: &mut Ui, k, v: f32| ui.glide(k, v * 255.0, 320.0) / 255.0; let now = Color { r: g(ui, "fr", c.r), g: g(ui, "fg", c.g), b: g(ui, "fb", c.b), a: 1.0 }; self.frame_now.set(now); let sided = tab_h == 0.0; ui.pen.fill(Rect::new(0.0, 0.0, wide, tab_h + 14.0), 0.0, if sided { p.surface } else { now });
        // --- toolbar, drawn first so the tab in front can join it
        let y = tab_h; ui.pen.fill(Rect::new(0.0, y, wide, tool_h.max(26.0)), 12.0, p.surface); ui.pen.fill(Rect::new(0.0, y + 12.0, wide, tool_h - 12.0), 0.0, p.surface);
        // --- tab row
        let badge = if self.private { 104.0 } else { 0.0 }; let right = wide - 3.0 * CAPTION - 32.0 - badge; let end = if sided { 0.0 } else { self.strip.draw(ui, self, Rect::new(8.0, 0.0, (right - 8.0 - 85.0).max(60.0), tab_h)) }; let my = |h: f32| (if sided { 34.0 } else { tab_h } - h) / 2.0; let edge = if sided { wide - 3.0 * CAPTION - badge - 44.0 } else { wide }; // with room to take hold of the window
        if !sided { self.tool(ui, Rect::new(end + 5.0, my(28.0), 30.0, 28.0), "plus", "New tab", "newTab", 17.0, |w| w.run("newTab")); }
        if self.private { let b = Rect::new(if sided { edge + 44.0 } else { right + 4.0 }, my(26.0), 94.0, 26.0); ui.pen.fill(b, 9.0, p.field); ui.pen.icon("eye-off", Rect::new(b.x + 9.0, b.y, 14.0, 26.0), 14.0, p.accent); ui.line("Private", Rect::new(b.x + 30.0, b.y, 60.0, 26.0), font(12.0), p.accent); ui.note("Private", b) }
        if !sided { self.tool(ui, Rect::new(right + badge, my(28.0), 30.0, 28.0), "chevron-down", "Search tabs", "searchTabs", 17.0, |w| w.run("searchTabs")); }
        let max = self.maximized(); for (n, (id, name, shape)) in [("min", "Minimize", "M 0 5.5 H 10"), ("max", if max { "Restore" } else { "Maximize" }, if max { "M 2.5 2.5 V 0.5 H 9.5 V 7.5 H 7.5 M 0.5 2.5 H 7.5 V 9.5 H 0.5 Z" } else { "M 0.5 0.5 H 9.5 V 9.5 H 0.5 Z" }), ("close", "Close", "M 0.5 0.5 L 9.5 9.5 M 9.5 0.5 L 0.5 9.5")].into_iter().enumerate() {
            let r = Rect::new(wide - (3 - n) as f32 * CAPTION, 0.0, CAPTION, 34.0); let k = ui.lit(id, true); let red = k > 0.5 && id == "close"; if k > 0.0 { ui.pen.fill(r, 0.0, if id == "close" { Color::of((0xC4, 0x2B, 0x1C)) } else { p.hover }.fade(k)) } let b = r.center(10.0, 10.0); ui.pen.shape_at(shape, b.x, b.y, if red { Color::of((255, 255, 255)) } else { p.text }, 1.0);
            let me = self.me.clone(); ui.add(El { rect: r, ..act(id, name, move || if let Some(w) = me.upgrade() { let h = w.hwnd(); unsafe { match id { "min" => { let _ = ShowWindow(h, SW_MINIMIZE); } "max" => { let _ = ShowWindow(h, if w.maximized() { SW_RESTORE } else { SW_MAXIMIZE }); } _ => { let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); } } } }) });
        }
        // --- toolbar buttons
        let Some(t) = self.active() else { return }; let narrow = edge - 12.0 < 620.0; let by = y + (tool_h - 32.0) / 2.0; let mut x = 7.0; let b = |w: &Rc<Self>, ui: &mut Ui, x: &mut f32, icon, name: &str, key, off: bool, f: fn(&Rc<Window>)| { let r = Rect::new(*x, by, 34.0, 32.0); *x += 36.0; w.tool_off(ui, r, icon, name, key, 17.0, off, f) };
        b(self, ui, &mut x, "arrow-left", "Back", "back", !t.can_back(), |w| w.run("back")); b(self, ui, &mut x, "arrow-right", "Forward", "forward", !t.can_forward(), |w| w.run("forward")); let busy = t.loading.get(); b(self, ui, &mut x, if busy { "x" } else { "rotate-cw" }, if busy { "Stop" } else { "Reload" }, "reload", false, |w| if let Some(t) = w.active() { w.run(if t.loading.get() { "stop" } else { "reload" }) }); if settings::cur().show_home { b(self, ui, &mut x, "house", "Home", "home", false, |w| w.run("home")) } let left = x;
        let has = downloads::all().iter().any(|d| d.private == self.private); let pins: Vec<_> = if self.private || narrow { vec![] } else { extensions::installed().into_iter().filter(|x| x.on && x.pinned).take(5).collect() }; let n = pins.len() + [has, !narrow, !narrow, !self.private, true].iter().filter(|v| **v).count(); x = edge - 7.0 - n as f32 * 36.0 + 2.0; let ar = Rect::new(left + 5.0, y + (tool_h - if tool_h < 40.0 { 30.0 } else { 34.0 }) / 2.0, (x - 6.0 - left - 5.0).max(60.0), if tool_h < 40.0 { 30.0 } else { 34.0 });
        if has { let going: Vec<_> = downloads::all().into_iter().filter(|d| d.running() && d.private == self.private).collect(); let on = !going.is_empty(); let r = Rect::new(x, by, 34.0, 32.0); x += 36.0; self.tool_off(ui, r, "", "Downloads", "downloads", 17.0, false, |w| w.show_downloads()); ui.pen.icon("download", r, if on { 13.0 } else { 17.0 }, if on { p.accent_text } else { p.text }); if on { let (got, all) = going.iter().filter(|d| d.total > 0).fold((0, 0), |a, d| (a.0 + d.received, a.1 + d.total)); let v = ui.glide("downloaded", if all > 0 { got as f32 / all as f32 } else { 0.0 }, 600.0).clamp(0.0, 0.999); let c = r.center(26.0, 26.0); ui.pen.outline(c, 13.0, 2.0, p.line); if v > 0.01 { let (s, k) = (v * std::f32::consts::TAU).sin_cos(); ui.pen.shape_at(&format!("M13 1A12 12 0 {} 1 {:.2} {:.2}", if v > 0.5 { 1 } else { 0 }, 13.0 + 12.0 * s, 13.0 - 12.0 * k), c.x, c.y, p.accent, 2.0) } } else { ui.jump("downloaded", 0.0) } }
        for e in pins { let r = Rect::new(x, by, 34.0, 32.0); x += 36.0; let (me, id) = (self.me.clone(), e.id.clone()); ui.icon_button(r, if e.icon.is_some() { "" } else { "puzzle" }, 17.0, p.text, El { tip: e.name.clone(), ..act(e.id.clone(), e.name.clone(), move || if let Some(w) = me.upgrade() { w.open_extension(&id) }) }); if let Some(i) = &e.icon { ui.pen.picture(i, r.center(18.0, 18.0), 1.0) } }
        if !narrow { b(self, ui, &mut x, "puzzle", "Extensions", "", false, |w| w.show_extensions()); b(self, ui, &mut x, "settings", "Settings", "", false, |w| w.open_internal("settings")) }
        if !self.private { let r = Rect::new(x, by, 34.0, 32.0); x += 36.0; let who = accounts::all().into_iter().next(); self.tool_off(ui, r, if who.is_some() { "" } else { "user" }, "Google accounts", "", 17.0, false, |w| w.show_accounts()); if let Some(a) = who { ui.avatar(&a, r.center(24.0, 24.0)) } }
        b(self, ui, &mut x, "ellipsis-vertical", "Menu", "", false, |w| w.show_main_menu());
        self.address.draw(ui, self, ar);
        // --- under the toolbar
        let mut under = y + tool_h; if self.shows_marks() { ui.pen.fill(Rect::new(0.0, under, wide, 36.0), 0.0, p.surface); marks::draw(ui, self, Rect::new(8.0, under, wide - 16.0, 34.0)); under += 36.0 } if let Some(q) = self.prompt() { self.draw_prompt(ui, &t, &q, Rect::new(0.0, under, wide, 46.0)) } self.draw_loading(ui, y + tool_h - 2.0);
    }
    /// The column of tabs, and the buttons above it.
    fn draw_side(self: &Rc<Self>, ui: &mut Ui) {
        let Some(r) = self.side() else { return }; let p = ui.p; let slim = self.slim(); ui.pen.fill(r, 0.0, self.frame_now.get()); let y = r.y + 6.0; let me = self.me.clone(); let toggle = act("slim", if slim { "Show tab names" } else { "Show only icons" }, move || { let _ = settings::set("sideSlim", (!slim).into()); if let Some(w) = me.upgrade() { w.layout() } });
        if slim { self.tool(ui, Rect::new(r.x + 9.0, y, 34.0, 32.0), "plus", "New tab", "newTab", 17.0, |w| w.run("newTab")) } else {
            let n = Rect::new(r.x + 8.0, y, r.w - 88.0, 32.0); let me = self.me.clone(); ui.row(n, false, El { focusable: true, tip: format!("New tab ({})", menus::pretty(&keys_for("newTab"))), ..act("New tab", "New tab", move || if let Some(w) = me.upgrade() { w.run("newTab") }) }); ui.pen.icon("plus", Rect::new(n.x + 11.0, n.y, 16.0, n.h), 16.0, p.text); ui.line("New tab", Rect::new(n.x + 35.0, n.y, n.w - 40.0, n.h), font(12.5), p.text);
            self.tool(ui, Rect::new(r.right() - 76.0, y, 34.0, 32.0), "search", "Search tabs", "searchTabs", 15.0, |w| w.run("searchTabs")); ui.icon_button(Rect::new(r.right() - 42.0, y, 34.0, 32.0), "panel-left", 16.0, p.text, El { tip: toggle.name.clone(), ..toggle })
        }
        self.strip.draw_side(ui, self, if slim { Rect { h: r.h - 38.0, ..r } } else { r }, slim); if slim { let b = Rect::new(r.x + 9.0, r.bottom() - 38.0, 34.0, 32.0); let me = self.me.clone(); let forced = !settings::cur().side_slim; ui.icon_button(b, "panel-left", 16.0, p.text, El { off: forced, tip: "Show tab names".into(), ..act("slim", "Show tab names", move || { let _ = settings::set("sideSlim", false.into()); if let Some(w) = me.upgrade() { w.layout() } }) }) }
    }
    fn tool(&self, ui: &mut Ui, r: Rect, icon: &'static str, name: &str, key: &'static str, size: f32, f: fn(&Rc<Window>)) { self.tool_off(ui, r, icon, name, key, size, false, f) }
    fn tool_off(&self, ui: &mut Ui, r: Rect, icon: &'static str, name: &str, key: &'static str, size: f32, off: bool, f: fn(&Rc<Window>)) {
        let me = self.me.clone(); let keys = keys_for(key); let id = match name { "Search tabs" => "search", "Menu" => "menu", "Downloads" => "downloads", "Stop" => "Reload", n => n }.to_string(); let c = ui.p.text;
        ui.icon_button(r, icon, size, c, El { off, auto: if name == "Menu" { "Menu" } else { "" }, tip: if keys.is_empty() { name.into() } else { format!("{name} ({})", menus::pretty(&keys)) }, ..act(id, name, move || if let Some(w) = me.upgrade() { f(&w) }) })
    }
    fn draw_prompt(&self, ui: &mut Ui, t: &Rc<Tab>, q: &Rc<Prompt>, r: Rect) {
        let since = { let mut p = self.prompted.borrow_mut(); if p.as_ref().is_none_or(|x| x.0.as_ptr() != Rc::as_ptr(q)) { *p = Some((Rc::downgrade(q), Instant::now())) } p.as_ref().map(|x| x.1) };
        let p = ui.p; ui.pen.fill(r, 0.0, p.surface); let mut x = r.right() - 36.0; let y = r.y + 7.0; let (a, b) = (t.clone(), q.clone()); ui.icon_button(Rect::new(x, y + 1.0, 28.0, 28.0), "x", 15.0, p.text, act("dismiss", "Dismiss", move || { a.dismiss(&b); crate::update::dismiss(&b) }));
        for (label, run, main) in q.buttons.iter().rev() { x -= button_width(label, *main) + 8.0; let (a, b, f) = (t.clone(), q.clone(), run.clone()); ui.text_button(x, y, 30.0, *main, El { since, ..act(format!("ask{label}"), *label, move || { f(); a.dismiss(&b) }) }); }
        ui.pen.icon(q.icon, Rect::new(14.0, y, 17.0, 30.0), 17.0, p.accent_text); let tr = Rect::new(42.0, y, (x - 50.0).max(10.0), 30.0); ui.line(&q.text, tr, font(13.0), p.text); ui.note(&q.text, tr)
    }
    /// A thin ray under the toolbar with a small star at its head. The engine doesn't report real progress, so it only ever says "working" and "done".
    fn draw_loading(&self, ui: &mut Ui, y: f32) {
        let on = self.active().is_some_and(|t| t.loading.get()); let was = self.loading.get(); if was.is_none_or(|w| w.0 != on) { if !on && was.is_none() { return } self.loading.set(Some((on, Instant::now()))) } let Some((_, t0)) = self.loading.get() else { return }; let t = t0.elapsed().as_secs_f32(); let reach = |t: f32| (1.0 - (-6.0 * (t / 7.0).min(1.0)).exp()) * 0.86; let p = ui.p;
        let (k, fade) = if on { if ui.can_move() { (reach(t), 1.0) } else { (0.6, 1.0) } } else { let f = (t / 0.16).min(1.0); let from = reach(1.0); (from + (1.0 - from) * f, 1.0 - ((t - 0.16) / 0.22).clamp(0.0, 1.0)) }; if !on && (fade <= 0.0 || !ui.can_move()) { return self.loading.set(None) } if t < 7.0 { ui.again() }
        let w = ui.w * k; ui.pen.fill(Rect::new(0.0, y, w, 2.0), 1.0, p.accent.fade(fade)); if w > 8.0 { ui.pen.solid("spark", Rect::new(w - 6.0, y - 4.0, 10.0, 10.0), 10.0, p.accent.fade(fade)) }
    }
    fn draw_notice(&self, ui: &mut Ui, n: &Notice) {
        let r = self.page(); let p = ui.p; ui.pen.fill(r, 0.0, p.surface); let wide = 400f32.min(r.w - 40.0); let x = r.x + (r.w - wide) / 2.0; let t = layout(&n.text, font(13.5).line(21.0), wide, true, Align::Left); let h = 30.0 + 14.0 + 28.0 + 6.0 + t.size().1 + 18.0 + 30.0; let mut y = r.y + ((r.h - h) / 2.0).max(10.0);
        ui.pen.icon(n.icon, Rect::new(x, y, 30.0, 30.0), 30.0, p.accent_text); y += 44.0; ui.para(n.title, x, y, wide, font(21.0).bold(), p.text); y += 34.0; y += ui.para(&n.text, x, y, wide, font(13.5).line(21.0), p.text2) + 18.0; let f = n.run.clone(); ui.text_button(x, y, 30.0, true, act("notice", n.button, move || f()));
    }

    // ---------- the frame ----------

    /// Leans the frame towards the colour of the site in front.
    fn colour_frame(&self, now: bool) {
        let p = theme::palette(self.private); let site = if settings::cur().site_tint && !self.private { self.active().filter(|t| !t.is_internal()).and_then(|t| t.icon.borrow().as_ref().and_then(|i| theme::dominant(i))) } else { None }; let c = site.map_or(p.frame, |s| p.frame.mix(s, if theme::look() == "dark" { 0.12 } else if p.dark { 0.26 } else { 0.3 })); if c == self.frame.replace(c) && !now { return }
        unsafe { let h = self.hwnd(); let dark = p.dark as i32; let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4); let v = c.colorref(); let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, (&raw const v).cast(), 4); } self.redraw()
    }
    fn save_place(&self) {
        if !self.ready.get() || self.full() || self.private || self.minimized() || self.closing.get() { return } let h = self.hwnd(); let max = self.maximized(); let mut r = RECT::default(); unsafe { if max { let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() }; let _ = GetWindowPlacement(h, &mut p); r = p.rcNormalPosition } else { let _ = GetWindowRect(h, &mut r); } }
        let k = unsafe { GetDpiForSystem() } as f64 / 96.0; let v = vec![r.left as f64 / k, r.top as f64 / k, (r.right - r.left) as f64 / k, (r.bottom - r.top) as f64 / k, max as i32 as f64]; if settings::cur().window.as_ref() == Some(&v) { return } settings::edit().window = Some(v); settings::touch("window")
    }

    fn message(self: &Rc<Self>, h: HWND, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> { unsafe {
        if self.surface.borrow().is_none() && m != WM_NCCALCSIZE && m != WM_GETMINMAXINFO { return None } // still being made
        let point = |l: LPARAM| { let mut p = POINT { x: (l.0 & 0xFFFF) as i16 as i32, y: ((l.0 >> 16) & 0xFFFF) as i16 as i32 }; let _ = ScreenToClient(h, &mut p); let k = self.surface().scale(); (p.x as f32 / k, p.y as f32 / k) };
        match m {
            // keep Windows' own invisible edges for resizing, but draw over the title bar
            WM_NCCALCSIZE if w.0 != 0 => { let p = &mut *(l.0 as *mut NCCALCSIZE_PARAMS); if self.full() { return Some(LRESULT(0)) } let top = p.rgrc[0].top; DefWindowProcW(h, m, w, l); p.rgrc[0].top = top; if IsZoomed(h).as_bool() { let d = windows::Win32::UI::HiDpi::GetDpiForWindow(h); p.rgrc[0].top += GetSystemMetricsForDpi(SM_CYSIZEFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d); super::surface::spare_hidden_taskbar(&mut p.rgrc[0]) } Some(LRESULT(0)) }
            WM_NCHITTEST => {
                let d = DefWindowProcW(h, m, w, l); if d.0 != HTCLIENT as isize || self.full() { return Some(d) } let (x, y) = point(l); let s = self.surface(); let wide = s.size().0;
                if y < 5.0 && !self.maximized() { return Some(LRESULT(if x < 10.0 { HTTOPLEFT } else if x > wide - 10.0 { HTTOPRIGHT } else { HTTOP } as isize)) }
                Some(LRESULT(match s.hit(x, y) { Some(e) if e.id == "max" => HTMAXBUTTON, Some(_) => HTCLIENT, None if y < self.handle() || self.side().is_some_and(|r| r.has(x, y)) => HTCAPTION, None => HTCLIENT } as isize))
            }
            WM_NCMOUSEMOVE => { let over = w.0 as u32 == HTMAXBUTTON; self.surface().set_hot(over.then(|| "max".into())); let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 }); over.then_some(LRESULT(0)) }
            WM_NCMOUSELEAVE => { if self.surface().hot().as_deref() == Some("max") { self.surface().set_hot(None) } None }
            WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN => { popup::pressed_in(h); self.address.close(); (w.0 as u32 == HTMAXBUTTON).then_some(LRESULT(0)) }
            WM_NCLBUTTONUP if w.0 as u32 == HTMAXBUTTON => { let _ = ShowWindow(h, if self.maximized() { SW_RESTORE } else { SW_MAXIMIZE }); Some(LRESULT(0)) }
            WM_LBUTTONDOWN => { let k = self.surface().scale(); let (x, y) = ((l.0 & 0xFFFF) as i16 as f32 / k, (l.0 >> 16) as i16 as f32 / k); if !self.address.rect().has(x, y) { self.address.close() } None }
            WM_GETMINMAXINFO => { let i = &mut *(l.0 as *mut MINMAXINFO); let k = self.surface.borrow().as_ref().map_or(1.0, |s| s.scale()); i.ptMinTrackSize = POINT { x: (420.0 * k) as i32, y: (320.0 * k) as i32 }; Some(LRESULT(0)) }
            WM_SIZE => {
                self.address.close(); let min = w.0 as u32 == SIZE_MINIMIZED; for t in self.shown() { if let (Some(c), Some(v)) = (t.controller(), t.core()) && (min || !crate::engine::com::yes(|p| c.IsVisible(p))) { let _ = c.SetIsVisible(!min); if let Ok(v) = v.cast::<ICoreWebView2_19>() { let _ = v.SetMemoryUsageTargetLevel(if min { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL }); } } }
                if !min { self.layout(); self.save_place(); let _ = UpdateWindow(h); } Some(LRESULT(0))
            }
            WM_MOVE => { self.address.close(); for t in self.shown() { if let Some(c) = t.controller() { let _ = c.NotifyParentWindowPositionChanged(); } } self.save_place(); None }
            WM_DPICHANGED => { let r = &*(l.0 as *const RECT); let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE); self.layout(); Some(LRESULT(0)) }
            WM_SETTINGCHANGE => { theme::system_changed(); None }
            WM_SETFOCUS => { self.web_focus.set(false); None }
            WM_ACTIVATE => {
                if w.0 & 0xFFFF == 0 { self.last_focus.set(GetFocus()); self.address.close(); popup::hide_tip(); return None } app::set_last(self); if self.web_focus.get() { let me = self.clone(); exec::post(move || me.focus_page()) } else { let f = self.last_focus.get(); let _ = SetFocus(Some(if IsWindow(Some(f)).as_bool() && IsWindowVisible(f).as_bool() { f } else { h })); } Some(LRESULT(0))
            }
            WM_CLOSE => { self.close(); Some(LRESULT(0)) }
            WM_QUERYENDSESSION => { app::session_ending(); Some(LRESULT(1)) }
            WM_DESTROY => { super::drop::refuse(h); app::closed(self); None }
            _ => None,
        }
    } }

    pub fn page_fullscreen(self: &Rc<Self>, on: bool) {
        let was = self.full_by_page.get(); self.fullscreen(on, self.full_by_person.get()); if was != on && let Some(m) = self.active().and_then(|t| t.mate()) { if on { m.hide() } else { self.beside_front() } self.layout() }
        // so that a page can't pass itself off as the browser or as Windows
        if on && !was && let Some(t) = self.active() { self.toast(&format!("{} is full screen. Press Esc to leave.", crate::core::omnibox::short_host(&crate::core::omnibox::host_of(&t.address())))) }
    }
    fn fullscreen(self: &Rc<Self>, page: bool, person: bool) {
        let was = self.full(); let h = self.hwnd(); let on = page || person; if on == was { self.full_by_page.set(page); self.full_by_person.set(person); return } self.address.close(); popup::close_all();
        unsafe {
            if on {
                let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() }; let _ = GetWindowPlacement(h, &mut p); let style = GetWindowLongW(h, GWL_STYLE); self.before.set(Some((p, style))); self.full_by_page.set(page); self.full_by_person.set(person); SetWindowLongW(h, GWL_STYLE, style & !(WS_CAPTION.0 | WS_THICKFRAME.0 | WS_MAXIMIZE.0) as i32);
                let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() }; let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut i); let r = i.rcMonitor; let _ = SetWindowPos(h, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED);
            } else { self.full_by_page.set(false); self.full_by_person.set(false); if let Some((p, style)) = self.before.take() { /* still marked as maximized, it would keep the size of the whole screen */ SetWindowLongW(h, GWL_STYLE, style & !(WS_MAXIMIZE.0 as i32)); let _ = SetWindowPos(h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED); let _ = SetWindowPlacement(h, &p); } self.colour_frame(true) }
        } self.layout()
    }

    // ---------- tabs ----------

    /// Opens a tab beside the one that asked for it, or at the end. No address leaves it empty, for a page that is opening a window itself.
    pub fn open_tab(self: &Rc<Self>, url: Option<&str>, front: bool, opener: Option<&Rc<Tab>>) -> Rc<Tab> {
        let t = Tab::new(self, self.private); if let Some(u) = url { *t.url.borrow_mut() = u.into() } let at = { let l = self.tabs.borrow(); match opener.and_then(|o| l.iter().position(|x| x.id == o.id)) { Some(i) => i + 1 + l[i + 1..].iter().take_while(|x| x.opened_by_page.get()).count(), None => l.len() } }; if let Some(o) = opener { t.opened_by_page.set(true); t.opener.set(o.id); *t.group.borrow_mut() = o.group.borrow().clone() } self.add(t, at, front, url.is_some())
    }
    pub fn open_at(self: &Rc<Self>, url: &str, at: usize, g: Option<&Rc<Group>>) -> Rc<Tab> { let t = Tab::new(self, self.private); *t.group.borrow_mut() = g.cloned(); *t.url.borrow_mut() = url.into(); self.add(t, at, true, true) }
    pub fn open_saved(self: &Rc<Self>, s: &SavedTab, at: Option<usize>, front: bool) -> Rc<Tab> { let t = Tab::new(self, self.private); t.restore(s); if let Some(g) = s.group.as_ref().filter(|_| !s.pinned) { *t.group.borrow_mut() = Some(self.group_like(g)) } let at = at.unwrap_or(usize::MAX); let t = self.add(t, at, front, false); if let Some(p) = &s.split { self.split_again(&t, p) } t }
    fn add(self: &Rc<Self>, t: Rc<Tab>, at: usize, front: bool, load: bool) -> Rc<Tab> {
        let at = self.spot(&t, at); self.tabs.borrow_mut().insert(at, t.clone()); self.strip.reveal(&t); if front { self.activate(&t) } else if load { self.load(&t) } self.redraw(); session::changed(); lifecycle::wake(); t
    }
    /// Runs `f` with what matters about each tab for where others can go.
    fn slots<R>(&self, f: impl FnOnce(&[groups::Slot]) -> R) -> R { let l: Vec<_> = self.tabs.borrow().iter().map(|t| (t.pinned.get(), t.group.borrow().as_ref().map(|g| g.id.clone()))).collect(); f(&l.iter().map(|s| (s.0, s.1.as_deref())).collect::<Vec<_>>()) }
    /// The nearest place a tab that isn't in the row yet may go.
    fn spot(&self, t: &Tab, at: usize) -> usize { let g = t.group.borrow().as_ref().map(|g| g.id.clone()); self.slots(|l| groups::spot(l, (t.pinned.get(), g.as_deref()), at)) }
    /// Moves a tab within the row, as near to `at` as its group allows.
    pub fn put(&self, t: &Rc<Tab>, at: usize) { let here = self.index(t); self.tabs.borrow_mut().retain(|x| x.id != t.id); let at = self.spot(t, if here < at { at - 1 } else { at }); self.tabs.borrow_mut().insert(at, t.clone()) }
    /// After a tab was dragged to where it is now, puts it in the group around it, or out of the one it left.
    pub fn settle(&self, t: &Tab) { let i = self.index(t); let id = self.slots(|l| groups::joins(l, i).map(str::to_string)); let g = id.and_then(|id| self.groups().into_iter().find(|g| g.id == id)); *t.group.borrow_mut() = g }
    /// The tab to show when the one at `i` goes: the next one, or the one before, but not one in a folded group if there's another.
    fn beside(l: &[Rc<Tab>], i: usize) -> Rc<Tab> { let l1 = || l[i + 1..].iter().chain(l[..i].iter().rev()); l1().find(|t| !t.folded()).or_else(|| l1().next()).unwrap_or(&l[i]).clone() }
    pub fn keep_closed(&self, g: Gone) { if self.private { self.closed.borrow_mut().push(Gone { id: session::number(), ..g }) } else { session::gone(g); } }
    pub fn load(self: &Rc<Self>, t: &Rc<Tab>) { let (w, t) = (self.clone(), t.clone()); exec::spawn(async move { match t.ensure(true).await { Ok(_) => lifecycle::wake(), Err(e) => w.engine_failed(e) } }) }

    pub fn full_by_page(&self) -> bool { self.full_by_page.get() }
    /// The other half of a split view was clicked, so it's now the one in front. It already has the keyboard.
    pub fn turn_to(self: &Rc<Self>, t: &Rc<Tab>) { super::panels::drop_offer(); *self.active.borrow_mut() = Some(t.clone()); self.address.close(); self.strip.reveal(t); self.loading.set(None); self.reflect(); self.layout(); session::changed() }
    pub fn activate(self: &Rc<Self>, t: &Rc<Tab>) {
        if !t.is_active() && t.is_shown() && t.awake() && !self.full_by_page.get() { let typing = self.address.focused(); self.turn_to(t); t.show(); return if !typing { self.focus_page() } }
        super::panels::drop_offer();
        if !self.tabs.borrow().iter().any(|x| x.id == t.id) { return } if t.folded() && let Some(g) = &*t.group.borrow() { g.folded.set(false); self.strip.folding() } let old = self.active(); if old.as_ref().is_some_and(|o| o.id == t.id) && t.awake() { return t.show() } let was = old.as_ref().and_then(|o| o.mate()); *self.active.borrow_mut() = Some(t.clone()); self.place_web_view(t);
        if t.awake() { t.show() } else if t.state.get() != State::Crashed && !t.url.borrow().is_empty() { t.last_active.set(Instant::now()); self.load(t) } let mate = t.mate().map(|m| m.id); for o in old.into_iter().chain(was) { if o.id != t.id && Some(o.id) != mate { o.hide() } } self.beside_front();
        self.strip.reveal(t); self.loading.set(None); self.reflect(); session::changed(); lifecycle::wake(); if self.full_by_page.get() { self.page_fullscreen(false) }
        // the keyboard goes back to the page, unless this is a new tab waiting for an address
        if self.address.focused() && !["", "about:blank"].contains(&t.url.borrow().as_str()) && !t.url.borrow().starts_with("starzline://newtab") { self.focus_page() }
    }
    pub fn close_tab(self: &Rc<Self>, t: &Rc<Tab>, by_mouse: bool) {
        let l = self.tabs.borrow().clone(); let Some(i) = l.iter().position(|x| x.id == t.id) else { return }; if l.len() == 1 { return self.close() } let u = t.address(); if omnibox::is_web_url(&u) || u.starts_with("file:") {
            let g = Gone { what: SavedWindow { tabs: vec![t.save()], active: 0 }, at: Some(i as u32), time: crate::core::now(), home: self.id, id: 0 }; self.keep_closed(g)
        }
        self.drop_tab(t, by_mouse)
    }
    /// Closes a tab that isn't the only one, without keeping it to reopen.
    pub fn drop_tab(self: &Rc<Self>, t: &Rc<Tab>, by_mouse: bool) {
        let l = self.tabs.borrow().clone(); let Some(i) = l.iter().position(|x| x.id == t.id) else { return }; if l.len() == 1 { return self.close() }
        if by_mouse { self.strip.hold(self) } let mate = t.mate(); let next = if let Some(m) = mate.clone().filter(|_| t.is_active()) { m } else if t.opened_by_page.get() && i > 0 && !l[i - 1].folded() { l[i - 1].clone() } else { Self::beside(&l, i) }; let was = t.is_active(); if was && mate.is_some() { self.activate(&next) } self.unsplit(t); let was = was && mate.is_none(); self.tabs.borrow_mut().retain(|x| x.id != t.id); if was { self.activate(&next) }
        if t.downloads.get() > 0 { t.hide(); self.orphans.borrow_mut().push(t.clone()) } else { t.dispose() } self.redraw(); session::changed(); // a closed tab's download carries on
    }
    /// Hands a tab to another window, page and all. A window left with none closes.
    pub fn give(self: &Rc<Self>, t: &Rc<Tab>, to: &Rc<Window>) { self.hand_over(t, to, false) }
    pub fn hand_over(self: &Rc<Self>, t: &Rc<Tab>, to: &Rc<Window>, grouped: bool) {
        let l = self.tabs.borrow().clone(); let Some(i) = l.iter().position(|x| x.id == t.id) else { return }; popup::close_all(); self.address.close();
        if l.len() == 1 {
            // downloads from tabs that were closed here go along, or closing this window would stop them
            let o = self.orphans.take(); for x in &o { x.move_to(to) } to.orphans.borrow_mut().extend(o); let c = self.closed.take(); to.closed.borrow_mut().splice(0..0, c); session::rehome(self.id, to.id); self.tabs.borrow_mut().clear(); self.active.take(); let _ = unsafe { ShowWindow(self.hwnd(), SW_HIDE) }; let me = self.clone(); exec::post(move || me.close())
        } else { let next = t.mate().unwrap_or_else(|| Self::beside(&l, i)); let was = t.is_active(); if was { self.activate(&next) } self.unsplit(t); self.tabs.borrow_mut().retain(|x| x.id != t.id); self.redraw() }
        if !grouped { t.group.take(); } t.pinned.set(false); t.opened_by_page.set(false); t.opener.set(0); t.move_to(to); to.add(t.clone(), usize::MAX, true, false);
    }
    /// The last few things closed, newest first. A private window only knows its own.
    pub fn recently_closed(&self, n: usize) -> Vec<Gone> { if self.private { self.closed.borrow().iter().rev().take(n).cloned().collect() } else { session::recent(n) } }
    /// Brings back the last thing closed, or the one asked for: a tab or a group to where it was, or a window with all its tabs.
    pub fn bring_back(self: &Rc<Self>, id: Option<u64>) {
        let g = if self.private { session::pick(&mut self.closed.borrow_mut(), id) } else { session::take(id) }; let Some(g) = g else { return self.toast("Nothing was closed recently.") };
        let Some(at) = g.at.filter(|_| !g.what.tabs.is_empty()) else { return app::reopen(&g, self) };
        let w = app::windows().into_iter().find(|w| w.id == g.home && w.private == self.private && !w.closing.get()).unwrap_or_else(|| self.clone()); { let l: Vec<_> = g.what.tabs.iter().enumerate().map(|(i, t)| w.open_saved(t, Some(at as usize + i), false)).collect(); w.activate(&l[(g.what.active.max(0) as usize).min(l.len() - 1)]); } if w.id != self.id { w.show_in_front() }
    }
    pub fn move_out(self: &Rc<Self>, t: &Rc<Tab>) { if self.tabs.borrow().len() > 1 && let Some(w) = app::create_at(self.private, None) { self.give(t, &w); w.focus_page() } }
    /// The size it has when it isn't maximized, in pixels.
    pub fn usual_size(&self) -> (i32, i32) { let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() }; let _ = unsafe { GetWindowPlacement(self.hwnd(), &mut p) }; let r = p.rcNormalPosition; (r.right - r.left, r.bottom - r.top) }
    /// Puts the window where the given spot in it, in our units, is under the pointer.
    pub fn carry(&self, p: POINT, x: f32, y: f32) { unsafe {
        let h = self.hwnd(); if self.maximized() { let _ = ShowWindow(h, SW_RESTORE); } let k = self.surface().scale(); let (mut o, mut r) = (POINT::default(), RECT::default()); let _ = ClientToScreen(h, &mut o); let _ = GetWindowRect(h, &mut r); // Windows keeps an invisible edge around it
        let _ = SetWindowPos(h, Some(HWND_TOP), p.x - (x * k) as i32 - (o.x - r.left), p.y - (y * k) as i32 - (o.y - r.top), 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
    } }
    /// The window whose row of tabs is under the pointer, looking through this one. Only what can really be seen there counts.
    pub fn row_under(&self, p: POINT) -> Option<Rc<Window>> { unsafe {
        let mut h = GetWindow(self.hwnd(), GW_HWNDNEXT).ok()?; loop {
            let mut r = RECT::default(); let mut cloaked = 0u32; let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4); let _ = GetWindowRect(h, &mut r); let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            if IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && cloaked == 0 && ex & (WS_EX_TRANSPARENT.0 | WS_EX_TOOLWINDOW.0) == 0 && PtInRect(&r, p).as_bool() {
                let w = app::windows().into_iter().find(|w| w.hwnd() == h).filter(|w| w.private == self.private && !w.full() && !w.closing.get() && !w.tabs.borrow().is_empty())?;
                let mut q = p; let _ = ScreenToClient(h, &mut q); let k = w.surface().scale(); let (x, y) = (q.x as f32 / k, q.y as f32 / k); return match w.side() { Some(s) => s.has(x, y), None => y >= 0.0 && y < w.rows().0 && x >= 0.0 && x < w.surface().size().0 - 3.0 * CAPTION }.then_some(w)
            }
            h = GetWindow(h, GW_HWNDNEXT).ok()?;
        }
    } }
    /// Let go after being dragged about by its tab. At the top of the screen it fills it, and at a side it takes half, as other windows do.
    pub fn dropped(&self, p: POINT) { unsafe {
        let h = self.hwnd(); let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() }; let _ = GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut i); let (m, a) = (i.rcMonitor, i.rcWork); let half = (a.right - a.left) / 2;
        if p.y <= m.top { let _ = ShowWindow(h, SW_MAXIMIZE); } else if p.x <= m.left || p.x >= m.right - 1 {
            let (mut r, mut f) = (RECT::default(), RECT::default()); let _ = GetWindowRect(h, &mut r); let _ = DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut f).cast(), size_of::<RECT>() as u32); let left = if p.x <= m.left { a.left } else { a.left + half };
            let _ = SetWindowPos(h, None, left - (f.left - r.left), a.top - (f.top - r.top), half + (f.left - r.left) + (r.right - f.right), a.bottom - a.top + (f.top - r.top) + (r.bottom - f.bottom), SWP_NOZORDER | SWP_NOACTIVATE);
        }
    } }
    pub fn download_finished(&self, t: &Rc<Tab>) { if t.downloads.get() == 0 { let mut o = self.orphans.borrow_mut(); let n = o.len(); o.retain(|x| x.id != t.id); if o.len() < n { let t = t.clone(); exec::post(move || t.dispose()) } } }
    pub fn download_started(self: &Rc<Self>, t: &Rc<Tab>) {
        self.redraw(); let w = self.clone(); exec::post(move || { w.surface().render(); w.show_downloads() }); let u = t.address(); if t.opened_by_page.get() && (u.is_empty() || u == "about:blank") && self.tabs.borrow().len() > 1 { self.close_tab(t, false) } // a link that opened a tab only to download
    }
    pub fn tab_changed(self: &Rc<Self>, t: &Rc<Tab>) { if t.is_active() { self.reflect() } else { self.redraw() } }

    /// Brings the window in line with the active tab.
    fn reflect(self: &Rc<Self>) {
        let Some(t) = self.active() else { return }; let _ = unsafe { SetWindowTextW(self.hwnd(), &HSTRING::from(format!("{} - Starzline{}", t.display_title(), if self.private { " (Private)" } else { "" }))) }; self.address.refresh(self);
        let crashed = t.state.get() == State::Crashed; let now = self.notice.borrow().as_ref().map(|n| (n.engine, n.tab)); match now { Some((true, _)) if !t.awake() => {} Some((false, id)) if crashed && id == t.id => {} None if !crashed => {} _ => { *self.notice.borrow_mut() = crashed.then(|| { let (w, t1) = (self.clone(), t.clone()); Notice { icon: "circle-alert", title: "This page stopped working", text: "The rest of the browser is fine. Reloading usually fixes it.".into(), button: "Reload", run: Rc::new(move || { t1.state.set(State::Suspended); *w.notice.borrow_mut() = None; w.load(&t1); w.layout() }), engine: false, tab: t.id } }) } }
        self.colour_frame(false); self.layout()
    }
    pub fn engine_failed(self: &Rc<Self>, e: String) {
        log(format!("Engine: {e}")); let w = self.clone(); *self.notice.borrow_mut() = Some(if env::runtime_version().is_none() { Notice { icon: "download", title: "One part is missing", text: "Starzline draws pages with Microsoft's WebView2, which isn't installed on this PC. It's a free download from Microsoft.".into(), button: "Get WebView2", run: Rc::new(|| shell::open_uri("https://go.microsoft.com/fwlink/p/?LinkId=2124703")), engine: true, tab: 0 } } else { Notice { icon: "circle-alert", title: "The page couldn't be opened", text: e, button: "Try again", run: Rc::new(move || { *w.notice.borrow_mut() = None; w.layout(); if let Some(t) = w.active() { w.load(&t) } }), engine: true, tab: 0 } }); self.layout()
    }
    /// The engine restarted: reload what's on screen and leave the rest asleep until it's needed.
    pub fn engine_lost(self: &Rc<Self>) { for t in self.tabs.borrow().clone() { t.engine_lost() } if let Some(t) = self.active() && !self.closing.get() && t.state.get() != State::Crashed { self.load(&t) } } // the engine also stops when the only page crashes, and that page waits for a Reload

    pub fn toggle_mute(&self, t: &Tab) { t.set_muted(!t.muted.get()); self.redraw(); session::changed() }
    pub fn toggle_pin(&self, t: &Rc<Tab>) { { let mut l = self.tabs.borrow_mut(); l.retain(|x| x.id != t.id); t.pinned.set(!t.pinned.get()); t.group.take(); let at = l.iter().filter(|x| x.pinned.get()).count(); l.insert(at, t.clone()) } self.redraw(); session::changed() }
    pub fn suspend_tab(self: &Rc<Self>, t: &Rc<Tab>) {
        if t.is_shown() { return self.toast("Switch to another tab first. The one you're using always stays awake.") } if let Some(why) = t.busy(true) { return self.toast(&format!("{why}, so it was left running.")) } let (w, t) = (self.clone(), t.clone());
        exec::spawn(async move {
            if t.suspend(true, false).await { let b = t.before.get(); return w.toast(&if b > 0 { format!("Suspended. It was using {}.", shell::size(b as f64)) } else { "Suspended.".into() }) }
            if t.unsent_typing() && dialogs::ask(w.hwnd(), w.private, "Suspend this tab?", &format!("You've typed something on “{}” that hasn't been sent. Suspending will lose it.", t.display_title()), &[("Keep it open", false), ("Suspend anyway", true)]).await == Some("Suspend anyway") { t.suspend(true, true).await; }
        })
    }
    pub fn open_internal(self: &Rc<Self>, page: &str) {
        let url = format!("starzline://{page}/"); let there = self.tabs.borrow().iter().find(|t| t.url.borrow().starts_with(&format!("starzline://{page}"))).cloned(); if let Some(t) = there { self.activate(&t); return self.focus_page() }
        match self.active() { Some(t) if ["starzline://newtab", "starzline://private"].iter().any(|p| t.url.borrow().starts_with(p)) => t.navigate(&url), _ => { self.open_tab(Some(&url), true, None); } } self.focus_page()
    }
    pub fn open_settings(self: &Rc<Self>, part: &str) { let url = format!("starzline://settings/#{part}"); let there = self.tabs.borrow().iter().find(|t| t.url.borrow().starts_with("starzline://settings")).cloned(); match there { Some(t) => { self.activate(&t); t.navigate(&url) } None => { self.open_tab(Some(&url), true, None); } } }
    pub fn home_url(&self) -> String { let h = settings::cur().homepage.clone(); if h.is_empty() { "starzline://newtab/".into() } else { h } }

    // ---------- focus and keyboard ----------

    pub fn web_got_focus(&self) { self.web_focus.set(true); popup::close_all() }
    pub fn focus_page(self: &Rc<Self>) { let Some(t) = self.active() else { return }; if t.awake() { t.focus() } else { let me = self.clone(); if self.address.focused() { self.take_focus() } exec::spawn(async move { for _ in 0..200 { exec::sleep(50).await; if me.address.focused() || !me.active().is_some_and(|a| a.id == t.id) { return } if t.awake() { return t.focus() } } }) } }
    pub fn focus_chrome(&self, from_end: bool) { if from_end { self.surface().set_focus(Some("menu".into()), true) } else { self.address.focus_all() } }
    /// A key pressed while something other than the page has the keyboard. True if it was used.
    pub fn key(self: &Rc<Self>, k: u16) -> bool {
        let v = VIRTUAL_KEY(k); let typing = self.address.focused(); let loading = self.active().is_some_and(|t| t.loading.get()); if v == VK_ESCAPE && (typing || !loading) { return false } if let Some(c) = commands::matching(k) { self.run(&c); return true } if input::ctrl() || input::alt() { return false }
        let s = self.surface(); match v { VK_TAB => { let back = input::shift(); if typing && s.focused().as_deref() != Some("address") { s.set_focus(Some("address".into()), false) } if !s.step_focus(back) { self.focus_page() } true } VK_RETURN | VK_SPACE if input::focused().is_none() => s.press_focused(), _ => false }
    }

    pub fn run(self: &Rc<Self>, c: &str) {
        let Some(t) = self.active() else { return }; let l = self.tabs.borrow().clone(); let i = self.index(&t); let go = |n: usize| { self.activate(&l[n]); self.focus_page() };
        // tabs in folded groups are passed over, as if they weren't there
        let seen: Vec<usize> = (0..l.len()).filter(|n| *n == i || !l[*n].folded()).collect(); let me = seen.iter().position(|n| *n == i).unwrap_or(0);
        match c {
            "newTab" => { self.open_tab(Some("starzline://newtab/"), true, None); self.address.focus_all() } "closeTab" => self.close_tab(&t, false), "closeWindow" => self.close(),
            "reopenTab" => self.bring_back(None),
            "newWindow" => { app::open_window(false, None); } "newPrivate" => { app::open_window(true, None); } "nextTab" => go(seen[(me + 1) % seen.len()]), "prevTab" => go(seen[(me + seen.len() - 1) % seen.len()]), "tabLast" => go(seen[seen.len() - 1]), "searchTabs" => self.show_tab_search(),
            "focusAddress" => if !self.full() { self.address.focus_all() }, "reload" => t.reload(false), "zoomIn" => t.zoom(Some(true)), "zoomOut" => t.zoom(Some(false)), "zoomReset" => t.zoom(None), "hardReload" => t.reload(true), "stop" => t.stop(), "back" => t.go_back(), "forward" => t.go_forward(), "home" => t.navigate(&self.home_url()), "bookmark" => self.show_bookmark_editor(),
            "bookmarks" | "history" | "downloads" | "memory" => self.open_internal(c), "bookmarkBar" => { let on = settings::cur().bookmark_bar == "always"; let _ = settings::set("bookmarkBar", if on { "never" } else { "always" }.into()); }
            "split" => self.toggle_split(),
            "suspendOthers" => { let w = self.clone(); exec::spawn(async move { let n = lifecycle::suspend_all().await; w.toast(&match n { 0 => "Nothing to suspend right now.".into(), 1 => "Suspended 1 tab.".into(), n => format!("Suspended {n} tabs.") }) }) }
            "clearData" => self.open_settings("privacy"), "fullscreen" => { let on = !self.full(); self.fullscreen(false, on) } _ => if let Some(n) = c.strip_prefix("tab").and_then(|n| n.parse::<usize>().ok()) && n >= 1 && n <= seen.len() { go(seen[n - 1]) },
        }
    }

    // ---------- reacting to changes elsewhere ----------

    pub fn hear(self: &Rc<Self>, e: &Event) {
        let profile = || self.tabs.borrow().iter().find_map(|t| t.core()).and_then(|v| env::profile(&v).ok());
        match e {
            Event::Theme => { self.colour_frame(true); if let Some(p) = profile() { env::apply_settings(&p, self.private) } popup::redraw_all() } Event::Bookmarks => self.layout(), Event::Downloads => { self.redraw(); if let Some(p) = &*self.downloads_panel.borrow() { p.redraw() } } Event::EngineLost => self.engine_lost(), Event::Update => self.layout(),
            Event::Setting(k) => { if k == "zoom" || k == "pageZoom" { let l = self.tabs.borrow().clone(); for t in l { t.fit_zoom() } popup::redraw_all() } if ["tracking", "savePasswords", "autofill", "downloadPath"].contains(&k.as_str()) && let Some(p) = profile() { env::apply_settings(&p, self.private) } if k.starts_with("shield") && !self.private && let Some(p) = profile() { exec::spawn(shield::sync(p)) } if k == "copySites" { for t in self.tabs.borrow().clone() { t.copying_changed() } } if k == "siteTint" { self.colour_frame(false) } if k != "window" { self.layout() } }
        }
    }

    // ---------- closing ----------

    pub fn close(self: &Rc<Self>) {
        if self.closing.get() { return } let running: i32 = self.tabs.borrow().iter().chain(self.orphans.borrow().iter()).map(|t| t.downloads.get()).sum();
        if running > 0 && !self.sure.get() && (app::count() == 1 || self.private) {
            if popup::dialog_open() { return } let w = self.clone(); let one = running == 1; let text = format!("{} still running. Closing now will stop {}.", if one { "A download is".into() } else { format!("{running} downloads are") }, if one { "it" } else { "them" });
            return exec::spawn(async move { if dialogs::ask(w.hwnd(), w.private, "Stop downloading?", &text, &[("Close anyway", false), ("Keep downloading", true)]).await == Some("Close anyway") { w.sure.set(true); w.close() } else { app::stay_open() } })
        }
        self.closing.set(true); popup::close_all(); self.address.drop_edit(); app::closing(self); for t in self.tabs.take().iter().chain(self.orphans.take().iter()) { t.dispose() } self.active.take(); self.notice.take(); let s = self.surface(); s.close();
    }
}

/// Where a new window goes, in pixels. Never larger than the screen, and never with the title bar out of reach: high display scaling leaves less room than it seems.
fn place(_private: bool) -> ((i32, i32, i32, i32), bool) {
    let k = unsafe { GetDpiForSystem() } as f64 / 96.0; let mut r = RECT::default(); let _ = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&raw mut r).cast()), Default::default()) }; let (l, t, ww, wh) = (r.left as f64 / k, r.top as f64 / k, (r.right - r.left) as f64 / k, (r.bottom - r.top) as f64 / k); let px = |x: f64, y: f64, w: f64, h: f64| ((x * k).round() as i32, (y * k).round() as i32, (w * k).round() as i32, (h * k).round() as i32);
    let (w, h) = ((ww * 0.94).clamp(420.0, 1240.0), (wh * 0.92).clamp(320.0, 820.0)); let s = settings::cur().window.clone(); let Some(s) = s.filter(|s| s.len() >= 5) else { return (px(l + ((ww - w) / 2.0).max(0.0), t + ((wh - h) / 2.0).max(0.0), w, h), false) };
    let m = |i| unsafe { GetSystemMetrics(i) } as f64 / k; let (sl, st, sw, sh) = (m(SM_XVIRTUALSCREEN), m(SM_YVIRTUALSCREEN), m(SM_CXVIRTUALSCREEN), m(SM_CYVIRTUALSCREEN)); let off = app::count() as f64 * 28.0; let (mut x, mut y, w, h) = (s[0] + off, s[1] + off, s[2].min(sw).max(420.0), s[3].min(sh).max(320.0));
    let seen = (x + w).min(sl + sw) - x.max(sl); if seen < 200.0 || y < st || y + 40.0 > st + sh { x = x.min(sl + sw - w).max(sl); y = y.min(st + sh - h).max(st) } (px(x, y, w, h), s[4] == 1.0)
}

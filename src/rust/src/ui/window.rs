//! One browser window: its layout, its tabs, and what each command does.
use super::address::Address;
use super::gfx::{Rect, font, layout, Align};
use super::orb::Orb;
use super::popup::{self, Popup};
use super::strip::Strip;
use super::surface::{El, Surface, Ui, act, button_width};
use super::theme::{self, Color};
use super::{dialogs, input, marks, menus};
use crate::core::{accounts, bookmarks, commands::{self, keys_for}, downloads, omnibox, paths::log, session::{self, SavedTab}, settings, shell};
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

const SIDE: f32 = 356.0; const CAPTION: f32 = 45.0;
#[derive(Clone)]
struct Notice { icon: &'static str, title: &'static str, text: String, button: &'static str, run: Rc<dyn Fn()>, engine: bool, tab: u32 }

pub struct Window {
    pub private: bool, me: Weak<Window>, surface: RefCell<Option<Rc<Surface>>>, orb: RefCell<Option<Rc<Orb>>>,
    pub tabs: RefCell<Vec<Rc<Tab>>>, active: RefCell<Option<Rc<Tab>>>, pub closed: RefCell<Vec<(SavedTab, usize)>>, orphans: RefCell<Vec<Rc<Tab>>>,
    pub strip: Strip, pub address: Address, pub downloads_panel: RefCell<Option<Rc<Popup>>>, notice: RefCell<Option<Notice>>,
    full_by_page: Cell<bool>, full_by_person: Cell<bool>, before: Cell<Option<(WINDOWPLACEMENT, i32)>>, pub web_focus: Cell<bool>, last_focus: Cell<HWND>, closing: Cell<bool>, sure: Cell<bool>, ready: Cell<bool>,
    frame: Cell<Color>, frame_now: Cell<Color>, loading: Cell<Option<(bool, Instant)>>, /** The question being asked, and since when. */ prompted: RefCell<Option<(Weak<Prompt>, Instant)>>, orb_in: Cell<f32>, orb_woke: Cell<Option<Instant>>,
}

impl Window {
    pub fn create(private: bool) -> Option<Rc<Self>> {
        let frame = theme::palette(private).frame;
        let w = Rc::new_cyclic(|me| Self { private, me: me.clone(), prompted: Default::default(), surface: Default::default(), orb: Default::default(), orb_in: Cell::new(0.0), orb_woke: Cell::new(None), tabs: Default::default(), active: Default::default(), closed: Default::default(), orphans: Default::default(), strip: Default::default(), address: Default::default(), downloads_panel: Default::default(), notice: Default::default(), full_by_page: Cell::new(false), full_by_person: Cell::new(false), before: Cell::new(None), web_focus: Cell::new(false), last_focus: Default::default(), closing: Cell::new(false), sure: Cell::new(false), ready: Cell::new(false), frame: Cell::new(frame), frame_now: Cell::new(frame), loading: Cell::new(None) });
        let ((x, y, cx, cy), max) = place(private); let (a, b) = (w.me.clone(), w.me.clone());
        let hook = Box::new(move |h: HWND, m: u32, wp: WPARAM, lp: LPARAM| a.upgrade().and_then(|w| w.message(h, m, wp, lp)));
        let s = Surface::new(None, if private { "Starzline (Private)" } else { "Starzline" }, WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, Default::default(), (x, y, cx, cy), private, Some(hook), move |ui| if let Some(w) = b.upgrade() { w.draw(ui) })?; let h = s.hwnd();
        let me = w.me.clone(); *s.wheel.borrow_mut() = Some(Rc::new(move |y, by| if let Some(w) = me.upgrade() { w.strip.wheel(y, by, &w) })); let me = w.me.clone(); *s.drag.borrow_mut() = Some(Rc::new(move |x, _, done| if let Some(w) = me.upgrade() { w.strip.drag(&w, x, done) })); *w.surface.borrow_mut() = Some(s);
        unsafe {
            let m = MARGINS { cyTopHeight: 1, ..Default::default() }; let _ = DwmExtendFrameIntoClientArea(h, &m); crate::app::set_icons(h, private); let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        w.address.attach(&w); w.colour_frame(true); w.layout(); let _ = unsafe { ShowWindow(h, if max { SW_SHOWMAXIMIZED } else { SW_SHOW }) }; w.ready.set(true); Some(w)
    }
    pub fn surface(&self) -> Rc<Surface> { self.surface.borrow().clone().expect("the window has been made") }
    pub fn hwnd(&self) -> HWND { self.surface.borrow().as_ref().map(|s| s.hwnd()).unwrap_or_default() }
    pub fn active(&self) -> Option<Rc<Tab>> { self.active.borrow().clone() }
    pub fn redraw(&self) { if let Some(s) = &*self.surface.borrow() { s.redraw() } }
    pub fn index(&self, t: &Tab) -> usize { self.tabs.borrow().iter().position(|x| x.id == t.id).unwrap_or(0) }
    pub fn minimized(&self) -> bool { unsafe { IsIconic(self.hwnd()).as_bool() } }
    fn maximized(&self) -> bool { unsafe { IsZoomed(self.hwnd()).as_bool() } }
    pub fn full(&self) -> bool { self.full_by_page.get() || self.full_by_person.get() }
    pub fn frame_colour(&self) -> Color { self.frame_now.get() }
    pub fn show_in_front(&self) { unsafe { if self.minimized() { let _ = ShowWindow(self.hwnd(), SW_RESTORE); } let _ = SetForegroundWindow(self.hwnd()); } }
    pub fn toast(&self, text: &str) { let s = self.surface(); popup::toast(s.hwnd(), self.private, s.to_screen(self.page()), text) }
    /// Takes the keyboard away from the page.
    pub fn take_focus(&self) { self.web_focus.set(false); unsafe { let _ = SetFocus(Some(self.hwnd())); } }

    // ---------- layout ----------

    fn rows(&self) -> (f32, f32) { if settings::cur().density == "compact" { (38.0, 38.0) } else { (42.0, 44.0) } }
    fn shows_marks(&self) -> bool { let Some(t) = self.active() else { return false }; let s = settings::cur(); let u = t.url.borrow(); (s.bookmark_bar == "always" || s.bookmark_bar == "newtab" && !self.private && (u.starts_with("starzline://newtab") || u.is_empty())) && !bookmarks::root().bar.kids().is_empty() }
    fn prompt(&self) -> Option<Rc<Prompt>> { self.active().and_then(|t| t.prompts.borrow().first().cloned()).or_else(|| if self.private { None } else { crate::update::notice() }) }
    /// Closing it was agreed to, downloads and all.
    pub fn let_go(&self) { self.sure.set(true) }
    fn top(&self) -> f32 { if self.full() { return 0.0 } let (a, b) = self.rows(); a + b + if self.shows_marks() { 36.0 } else { 0.0 } + if self.prompt().is_some() { 46.0 } else { 0.0 } }
    fn side(&self) -> f32 { if self.orb.borrow().is_some() && !self.full() { SIDE } else { 0.0 } }
    /// Where the page goes.
    fn page(&self) -> Rect { let (w, h) = self.surface().size(); let t = self.top(); Rect::new(0.0, t, (w - self.side()).max(1.0), (h - t).max(1.0)) }
    /// Puts everything in its place after a change of size or of what's shown.
    pub fn layout(&self) {
        if self.surface.borrow().is_none() || self.minimized() { return } let s = self.surface(); s.extent.set(if self.notice.borrow().is_some() { None } else { Some(self.top()) });
        self.place_orb();
        if let Some(t) = self.active() { self.place_web_view(&t) } s.redraw();
    }
    /// Orb looks around once when the pointer comes over him, then is still again.
    fn orb_wakes(&self, ui: &mut Ui) -> Option<f32> {
        let hot = ui.is_hot("Orb assistant"); if self.orb_woke.get().is_none() && hot && ui.can_move() { self.orb_woke.set(Some(Instant::now())) } let t = self.orb_woke.get()?.elapsed().as_secs_f32();
        if t < 2.4 { ui.again(); Some(t) } else { if !hot { self.orb_woke.set(None) } None }
    }
    fn place_orb(&self) {
        if self.surface.borrow().is_none() { return } let s = self.surface();
        if let Some(o) = &*self.orb.borrow() { let (w, h) = s.size(); let t = self.top(); let k = s.scale(); let px = |v: f32| (v * k).round() as i32; unsafe { let _ = SetWindowPos(o.hwnd(), None, px(w) - px(SIDE) + px(self.orb_in.get()), px(t), px(SIDE), px(h) - px(t), SWP_NOZORDER | SWP_NOACTIVATE | if self.full() { SWP_HIDEWINDOW } else { SWP_SHOWWINDOW }); } }
    }
    // hidden tabs are placed when shown, so dragging the window edge only costs one page's layout
    pub fn place_web_view(&self, t: &Tab) { if let Some(c) = t.controller() { let s = self.surface(); let k = s.scale(); let r = self.page(); let px = |v: f32| (v * k).round() as i32; let _ = unsafe { c.SetBounds(RECT { left: px(r.x), top: px(r.y), right: px(r.right()), bottom: px(r.bottom()) }) }; } }

    // ---------- drawing ----------

    fn draw(self: &Rc<Self>, ui: &mut Ui) {
        if let Some(n) = self.notice.borrow().clone() { self.draw_notice(ui, &n) } if self.full() { return } let p = ui.p; let (tab_h, tool_h) = self.rows(); let wide = ui.w; let c = self.frame.get(); let g = |ui: &mut Ui, k, v: f32| ui.glide(k, v * 255.0, 320.0) / 255.0; let now = Color { r: g(ui, "fr", c.r), g: g(ui, "fg", c.g), b: g(ui, "fb", c.b), a: 1.0 }; self.frame_now.set(now); ui.pen.fill(Rect::new(0.0, 0.0, wide, tab_h + 14.0), 0.0, now);
        // --- toolbar, drawn first so the tab in front can join it
        let y = tab_h; ui.pen.fill(Rect::new(0.0, y, wide, tool_h.max(26.0)), 12.0, p.surface); ui.pen.fill(Rect::new(0.0, y + 12.0, wide, tool_h - 12.0), 0.0, p.surface);
        // --- tab row
        let badge = if self.private { 104.0 } else { 0.0 }; let right = wide - 3.0 * CAPTION - 32.0 - badge; let end = self.strip.draw(ui, self, Rect::new(8.0, 0.0, (right - 8.0 - 85.0).max(60.0), tab_h)); let my = |h: f32| (tab_h - h) / 2.0;
        self.tool(ui, Rect::new(end + 5.0, my(28.0), 30.0, 28.0), "plus", "New tab", "newTab", 17.0, |w| w.run("newTab"));
        if self.private { let b = Rect::new(right + 4.0, my(26.0), 94.0, 26.0); ui.pen.fill(b, 9.0, p.field); ui.pen.icon("eye-off", Rect::new(b.x + 9.0, b.y, 14.0, 26.0), 14.0, p.accent); ui.line("Private", Rect::new(b.x + 30.0, b.y, 60.0, 26.0), font(12.0), p.accent); ui.note("Private", b) }
        self.tool(ui, Rect::new(right + badge, my(28.0), 30.0, 28.0), "chevron-down", "Search tabs", "searchTabs", 17.0, |w| w.run("searchTabs"));
        let max = self.maximized(); for (n, (id, name, shape)) in [("min", "Minimize", "M 0 5.5 H 10"), ("max", if max { "Restore" } else { "Maximize" }, if max { "M 2.5 2.5 V 0.5 H 9.5 V 7.5 H 7.5 M 0.5 2.5 H 7.5 V 9.5 H 0.5 Z" } else { "M 0.5 0.5 H 9.5 V 9.5 H 0.5 Z" }), ("close", "Close", "M 0.5 0.5 L 9.5 9.5 M 9.5 0.5 L 0.5 9.5")].into_iter().enumerate() {
            let r = Rect::new(wide - (3 - n) as f32 * CAPTION, 0.0, CAPTION, 34.0); let k = ui.lit(id, true); let red = k > 0.5 && id == "close"; if k > 0.0 { ui.pen.fill(r, 0.0, if id == "close" { Color::of((0xC4, 0x2B, 0x1C)) } else { p.hover }.fade(k)) } let b = r.center(10.0, 10.0); ui.pen.shape_at(shape, b.x, b.y, if red { Color::of((255, 255, 255)) } else { p.text }, 1.0);
            let me = self.me.clone(); ui.add(El { rect: r, ..act(id, name, move || if let Some(w) = me.upgrade() { let h = w.hwnd(); unsafe { match id { "min" => { let _ = ShowWindow(h, SW_MINIMIZE); } "max" => { let _ = ShowWindow(h, if w.maximized() { SW_RESTORE } else { SW_MAXIMIZE }); } _ => { let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)); } } } }) });
        }
        // --- toolbar buttons
        let Some(t) = self.active() else { return }; let narrow = wide - 12.0 < 620.0; let by = y + (tool_h - 32.0) / 2.0; let mut x = 7.0; let b = |w: &Rc<Self>, ui: &mut Ui, x: &mut f32, icon, name: &str, key, off: bool, f: fn(&Rc<Window>)| { let r = Rect::new(*x, by, 34.0, 32.0); *x += 36.0; w.tool_off(ui, r, icon, name, key, 17.0, off, f) };
        b(self, ui, &mut x, "arrow-left", "Back", "back", !t.can_back(), |w| w.run("back")); b(self, ui, &mut x, "arrow-right", "Forward", "forward", !t.can_forward(), |w| w.run("forward")); let busy = t.loading.get(); b(self, ui, &mut x, if busy { "x" } else { "rotate-cw" }, if busy { "Stop" } else { "Reload" }, "reload", false, |w| if let Some(t) = w.active() { w.run(if t.loading.get() { "stop" } else { "reload" }) }); if settings::cur().show_home { b(self, ui, &mut x, "house", "Home", "home", false, |w| w.run("home")) } let left = x;
        let (orb, has) = (settings::cur().ai_button && !self.private, downloads::all().iter().any(|d| d.private == self.private)); let pins: Vec<_> = if self.private || narrow { vec![] } else { extensions::installed().into_iter().filter(|x| x.on && x.pinned).take(5).collect() }; let n = pins.len() + [has, orb, !narrow, !narrow, !self.private, true].iter().filter(|v| **v).count(); x = wide - 7.0 - n as f32 * 36.0 + 2.0; let ar = Rect::new(left + 5.0, y + (tool_h - if tool_h < 40.0 { 30.0 } else { 34.0 }) / 2.0, (x - 6.0 - left - 5.0).max(60.0), if tool_h < 40.0 { 30.0 } else { 34.0 });
        if has { let going: Vec<_> = downloads::all().into_iter().filter(|d| d.running() && d.private == self.private).collect(); let on = !going.is_empty(); let r = Rect::new(x, by, 34.0, 32.0); x += 36.0; self.tool_off(ui, r, "", "Downloads", "downloads", 17.0, false, |w| w.show_downloads()); ui.pen.icon("download", r, if on { 13.0 } else { 17.0 }, if on { p.accent_text } else { p.text }); if on { let (got, all) = going.iter().filter(|d| d.total > 0).fold((0, 0), |a, d| (a.0 + d.received, a.1 + d.total)); let v = ui.glide("downloaded", if all > 0 { got as f32 / all as f32 } else { 0.0 }, 600.0).clamp(0.0, 0.999); let c = r.center(26.0, 26.0); ui.pen.outline(c, 13.0, 2.0, p.line); if v > 0.01 { let (s, k) = (v * std::f32::consts::TAU).sin_cos(); ui.pen.shape_at(&format!("M13 1A12 12 0 {} 1 {:.2} {:.2}", if v > 0.5 { 1 } else { 0 }, 13.0 + 12.0 * s, 13.0 - 12.0 * k), c.x, c.y, p.accent, 2.0) } } else { ui.jump("downloaded", 0.0) } }
        if orb { let r = Rect::new(x, by, 34.0, 32.0); x += 36.0; self.tool_off(ui, r, "", "Orb assistant", "assistant", 17.0, false, |w| w.run("assistant")); let t = self.orb_wakes(ui); let k = ui.lit("Orb assistant", true); let s = 19.0 + 1.5 * k; ui.pen.orb(r.center(s, s), &p, t) }
        for e in pins { let r = Rect::new(x, by, 34.0, 32.0); x += 36.0; let (me, id) = (self.me.clone(), e.id.clone()); ui.icon_button(r, if e.icon.is_some() { "" } else { "puzzle" }, 17.0, p.text, El { tip: e.name.clone(), ..act(e.id.clone(), e.name.clone(), move || if let Some(w) = me.upgrade() { w.open_extension(&id) }) }); if let Some(i) = &e.icon { ui.pen.picture(i, r.center(18.0, 18.0), 1.0) } }
        if !narrow { b(self, ui, &mut x, "puzzle", "Extensions", "", false, |w| w.show_extensions()); b(self, ui, &mut x, "settings", "Settings", "", false, |w| w.open_internal("settings")) }
        if !self.private { let r = Rect::new(x, by, 34.0, 32.0); x += 36.0; let who = accounts::all().into_iter().next(); self.tool_off(ui, r, if who.is_some() { "" } else { "user" }, "Google accounts", "", 17.0, false, |w| w.show_accounts()); if let Some(a) = who { ui.avatar(&a, r.center(24.0, 24.0)) } }
        b(self, ui, &mut x, "ellipsis-vertical", "Menu", "", false, |w| w.show_main_menu());
        self.address.draw(ui, self, ar);
        // --- under the toolbar
        let mut under = y + tool_h; if self.shows_marks() { ui.pen.fill(Rect::new(0.0, under, wide, 36.0), 0.0, p.surface); marks::draw(ui, self, Rect::new(8.0, under, wide - 16.0, 34.0)); under += 36.0 } if let Some(q) = self.prompt() { self.draw_prompt(ui, &t, &q, Rect::new(0.0, under, wide, 46.0)) } self.draw_loading(ui, y + tool_h - 2.0);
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
            WM_NCCALCSIZE if w.0 != 0 => { let p = &mut *(l.0 as *mut NCCALCSIZE_PARAMS); if self.full() { return Some(LRESULT(0)) } let top = p.rgrc[0].top; DefWindowProcW(h, m, w, l); p.rgrc[0].top = top; if IsZoomed(h).as_bool() { let d = windows::Win32::UI::HiDpi::GetDpiForWindow(h); p.rgrc[0].top += GetSystemMetricsForDpi(SM_CYSIZEFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d) } Some(LRESULT(0)) }
            WM_NCHITTEST => {
                let d = DefWindowProcW(h, m, w, l); if d.0 != HTCLIENT as isize || self.full() { return Some(d) } let (x, y) = point(l); let s = self.surface(); let wide = s.size().0;
                if y < 5.0 && !self.maximized() { return Some(LRESULT(if x < 10.0 { HTTOPLEFT } else if x > wide - 10.0 { HTTOPRIGHT } else { HTTOP } as isize)) }
                Some(LRESULT(match s.hit(x, y) { Some(e) if e.id == "max" => HTMAXBUTTON, Some(_) => HTCLIENT, None if y < self.rows().0 => HTCAPTION, None => HTCLIENT } as isize))
            }
            WM_NCMOUSEMOVE => { let over = w.0 as u32 == HTMAXBUTTON; self.surface().set_hot(over.then(|| "max".into())); let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 }); over.then_some(LRESULT(0)) }
            WM_NCMOUSELEAVE => { if self.surface().hot().as_deref() == Some("max") { self.surface().set_hot(None) } None }
            WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN => { popup::pressed_in(h); self.address.close(); (w.0 as u32 == HTMAXBUTTON).then_some(LRESULT(0)) }
            WM_NCLBUTTONUP if w.0 as u32 == HTMAXBUTTON => { let _ = ShowWindow(h, if self.maximized() { SW_RESTORE } else { SW_MAXIMIZE }); Some(LRESULT(0)) }
            WM_LBUTTONDOWN => { let k = self.surface().scale(); let (x, y) = ((l.0 & 0xFFFF) as i16 as f32 / k, (l.0 >> 16) as i16 as f32 / k); if !self.address.rect().has(x, y) { self.address.close() } None }
            WM_GETMINMAXINFO => { let i = &mut *(l.0 as *mut MINMAXINFO); let k = self.surface.borrow().as_ref().map_or(1.0, |s| s.scale()); i.ptMinTrackSize = POINT { x: (420.0 * k) as i32, y: (320.0 * k) as i32 }; Some(LRESULT(0)) }
            WM_SIZE => {
                self.address.close(); let min = w.0 as u32 == SIZE_MINIMIZED; if let Some(t) = self.active() && let (Some(c), Some(v)) = (t.controller(), t.core()) && (min || !crate::engine::com::yes(|p| c.IsVisible(p))) { let _ = c.SetIsVisible(!min); if let Ok(v) = v.cast::<ICoreWebView2_19>() { let _ = v.SetMemoryUsageTargetLevel(if min { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL }); } }
                if !min { self.layout(); self.save_place(); let _ = UpdateWindow(h); } Some(LRESULT(0))
            }
            WM_MOVE => { self.address.close(); if let Some(c) = self.active().and_then(|t| t.controller()) { let _ = c.NotifyParentWindowPositionChanged(); } self.save_place(); None }
            WM_DPICHANGED => { let r = &*(l.0 as *const RECT); let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE); self.layout(); Some(LRESULT(0)) }
            WM_SETTINGCHANGE => { theme::system_changed(); None }
            WM_SETFOCUS => { self.web_focus.set(false); None }
            WM_ACTIVATE => {
                if w.0 & 0xFFFF == 0 { self.last_focus.set(GetFocus()); self.address.close(); popup::hide_tip(); return None } app::set_last(self); if self.web_focus.get() { let me = self.clone(); exec::post(move || me.focus_page()) } else { let f = self.last_focus.get(); let _ = SetFocus(Some(if IsWindow(Some(f)).as_bool() && IsWindowVisible(f).as_bool() { f } else { h })); } Some(LRESULT(0))
            }
            WM_CLOSE => { self.close(); Some(LRESULT(0)) }
            WM_QUERYENDSESSION => { app::session_ending(); Some(LRESULT(1)) }
            WM_DESTROY => { app::closed(self); None }
            _ => None,
        }
    } }

    pub fn page_fullscreen(self: &Rc<Self>, on: bool) {
        let was = self.full_by_page.get(); self.fullscreen(on, self.full_by_person.get());
        // so that a page can't pass itself off as the browser or as Windows
        if on && !was && let Some(t) = self.active() { self.toast(&format!("{} is full screen. Press Esc to leave.", crate::core::omnibox::short_host(&crate::core::omnibox::host_of(&t.address())))) }
    }
    fn fullscreen(self: &Rc<Self>, page: bool, person: bool) {
        let was = self.full(); let h = self.hwnd(); let on = page || person; if on == was { self.full_by_page.set(page); self.full_by_person.set(person); return } self.address.close(); popup::close_all();
        unsafe {
            if on {
                let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() }; let _ = GetWindowPlacement(h, &mut p); let style = GetWindowLongW(h, GWL_STYLE); self.before.set(Some((p, style))); self.full_by_page.set(page); self.full_by_person.set(person); SetWindowLongW(h, GWL_STYLE, style & !(WS_CAPTION.0 | WS_THICKFRAME.0 | WS_MAXIMIZE.0) as i32);
                let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() }; let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut i); let r = i.rcMonitor; let _ = SetWindowPos(h, Some(HWND_TOPMOST), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED);
            } else { self.full_by_page.set(false); self.full_by_person.set(false); if let Some((p, style)) = self.before.take() { SetWindowLongW(h, GWL_STYLE, style); let _ = SetWindowPos(h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED); let _ = SetWindowPlacement(h, &p); } self.colour_frame(true) }
        } self.layout()
    }

    // ---------- tabs ----------

    /// Opens a tab beside the one that asked for it, or at the end. No address leaves it empty, for a page that is opening a window itself.
    pub fn open_tab(self: &Rc<Self>, url: Option<&str>, front: bool, opener: Option<&Rc<Tab>>) -> Rc<Tab> {
        let t = Tab::new(self, self.private); if let Some(u) = url { *t.url.borrow_mut() = u.into() } let at = { let l = self.tabs.borrow(); match opener.and_then(|o| l.iter().position(|x| x.id == o.id)) { Some(i) => i + 1 + l[i + 1..].iter().take_while(|x| x.opened_by_page.get()).count(), None => l.len() } }; if let Some(o) = opener { t.opened_by_page.set(true); t.opener.set(o.id) } self.add(t, at, front, url.is_some())
    }
    pub fn open_at(self: &Rc<Self>, url: &str, at: usize) -> Rc<Tab> { let t = Tab::new(self, self.private); *t.url.borrow_mut() = url.into(); self.add(t, at, true, true) }
    pub fn open_saved(self: &Rc<Self>, s: &SavedTab, at: Option<usize>, front: bool) -> Rc<Tab> { let t = Tab::new(self, self.private); t.restore(s); let at = at.unwrap_or(usize::MAX); self.add(t, at, front, false) }
    fn add(self: &Rc<Self>, t: Rc<Tab>, at: usize, front: bool, load: bool) -> Rc<Tab> {
        { let mut l = self.tabs.borrow_mut(); let pins = l.iter().filter(|x| x.pinned.get()).count(); let at = if t.pinned.get() { at.min(pins) } else { at.clamp(pins, l.len()) }; l.insert(at, t.clone()) } self.strip.reveal(&t); if front { self.activate(&t) } else if load { self.load(&t) } self.redraw(); session::changed(); lifecycle::wake(); t
    }
    fn load(self: &Rc<Self>, t: &Rc<Tab>) { let (w, t) = (self.clone(), t.clone()); exec::spawn(async move { match t.ensure(true).await { Ok(_) => lifecycle::wake(), Err(e) => w.engine_failed(e) } }) }

    pub fn activate(self: &Rc<Self>, t: &Rc<Tab>) {
        super::panels::drop_offer();
        if !self.tabs.borrow().iter().any(|x| x.id == t.id) { return } let old = self.active(); if old.as_ref().is_some_and(|o| o.id == t.id) && t.awake() { return t.show() } *self.active.borrow_mut() = Some(t.clone()); self.place_web_view(t);
        if t.awake() { t.show() } else if t.state.get() != State::Crashed && !t.url.borrow().is_empty() { t.last_active.set(Instant::now()); self.load(t) } if let Some(o) = old.filter(|o| o.id != t.id) { o.hide() }
        self.strip.reveal(t); self.loading.set(None); self.reflect(); session::changed(); lifecycle::wake(); if let Some(o) = &*self.orb.borrow() { o.redraw() } if self.full_by_page.get() { self.page_fullscreen(false) }
        // the keyboard goes back to the page, unless this is a new tab waiting for an address
        if self.address.focused() && !["", "about:blank"].contains(&t.url.borrow().as_str()) && !t.url.borrow().starts_with("starzline://newtab") { self.focus_page() }
    }
    pub fn close_tab(self: &Rc<Self>, t: &Rc<Tab>, by_mouse: bool) {
        let l = self.tabs.borrow().clone(); let Some(i) = l.iter().position(|x| x.id == t.id) else { return }; let u = t.address(); if omnibox::is_web_url(&u) || u.starts_with("file:") { self.closed.borrow_mut().push((t.save(), i)) } if l.len() == 1 { return self.close() }
        if by_mouse { self.strip.hold(self) } let next = if t.opened_by_page.get() && i > 0 { &l[i - 1] } else { l.get(i + 1).unwrap_or(&l[i.saturating_sub(1)]) }; let was = t.is_active(); self.tabs.borrow_mut().remove(i); if was { self.activate(next) }
        if t.downloads.get() > 0 { t.hide(); self.orphans.borrow_mut().push(t.clone()) } else { t.dispose() } self.redraw(); session::changed(); // a closed tab's download carries on
    }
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
    pub fn toggle_pin(&self, t: &Rc<Tab>) { { let mut l = self.tabs.borrow_mut(); l.retain(|x| x.id != t.id); t.pinned.set(!t.pinned.get()); let at = l.iter().filter(|x| x.pinned.get()).count(); l.insert(at, t.clone()) } self.redraw(); session::changed() }
    pub fn suspend_tab(self: &Rc<Self>, t: &Rc<Tab>) {
        if t.is_active() { return self.toast("Switch to another tab first. The one you're using always stays awake.") } if let Some(why) = t.busy(true) { return self.toast(&format!("{why}, so it was left running.")) } let (w, t) = (self.clone(), t.clone());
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
        let orb = self.orb.borrow().clone().filter(|o| o.has_focus()); let s = orb.as_ref().map_or_else(|| self.surface(), |o| o.surface()); match v { VK_TAB => { let back = input::shift(); if typing && s.focused().as_deref() != Some("address") { s.set_focus(Some("address".into()), false) } if !s.step_focus(back) { self.focus_page() } true } VK_RETURN | VK_SPACE if input::focused().is_none() => s.press_focused(), _ => false }
    }

    pub fn run(self: &Rc<Self>, c: &str) {
        let Some(t) = self.active() else { return }; let l = self.tabs.borrow().clone(); let i = self.index(&t); let go = |n: usize| { self.activate(&l[n]); self.focus_page() };
        match c {
            "newTab" => { self.open_tab(Some("starzline://newtab/"), true, None); self.address.focus_all() } "closeTab" => self.close_tab(&t, false), "closeWindow" => self.close(),
            "reopenTab" => { let last = self.closed.borrow_mut().pop(); match last { Some((s, at)) => { self.open_saved(&s, Some(at), true); } None => self.toast("No recently closed tabs in this window.") } }
            "newWindow" => { app::open_window(false, None); } "newPrivate" => { app::open_window(true, None); } "nextTab" => go((i + 1) % l.len()), "prevTab" => go((i + l.len() - 1) % l.len()), "tabLast" => go(l.len() - 1), "searchTabs" => self.show_tab_search(),
            "focusAddress" => if !self.full() { self.address.focus_all() }, "reload" => t.reload(false), "zoomIn" => t.zoom(Some(true)), "zoomOut" => t.zoom(Some(false)), "zoomReset" => t.zoom(None), "hardReload" => t.reload(true), "stop" => t.stop(), "back" => t.go_back(), "forward" => t.go_forward(), "home" => t.navigate(&self.home_url()), "bookmark" => self.show_bookmark_editor(),
            "bookmarks" | "history" | "downloads" | "memory" => self.open_internal(c), "bookmarkBar" => { let on = settings::cur().bookmark_bar == "always"; let _ = settings::set("bookmarkBar", if on { "never" } else { "always" }.into()); }
            "suspendOthers" => { let w = self.clone(); exec::spawn(async move { let n = lifecycle::suspend_all().await; w.toast(&match n { 0 => "Nothing to suspend right now.".into(), 1 => "Suspended 1 tab.".into(), n => format!("Suspended {n} tabs.") }) }) }
            "assistant" => self.toggle_orb(), "clearData" => self.open_settings("privacy"), "fullscreen" => { let on = !self.full(); self.fullscreen(false, on) } _ => if let Some(n) = c.strip_prefix("tab").and_then(|n| n.parse::<usize>().ok()) && n >= 1 && n <= l.len() { go(n - 1) },
        }
    }

    // ---------- Orb ----------

    fn toggle_orb(self: &Rc<Self>) { if self.private { return self.toast("Orb is off in private windows, because it sends page text to an AI company.") } if self.orb.borrow().is_some() { self.close_orb(); return self.focus_page() } let o = Orb::new(self); *self.orb.borrow_mut() = o.clone(); if let Some(o) = &o && super::surface::motion() { self.orb_in.set(90.0); let (me, start) = (self.me.clone(), Instant::now()); let s = o.surface(); *s.tick.borrow_mut() = Some(Rc::new(move || { let Some(w) = me.upgrade() else { return false }; let t = (start.elapsed().as_secs_f32() / 0.28).min(1.0); w.orb_in.set(90.0 * (1.0 - t).powi(4)); w.place_orb(); t < 1.0 })); s.next_frame() } self.layout(); if let Some(o) = o { o.focus() } }
    fn close_orb(&self) { let o = self.orb.borrow_mut().take(); if let Some(o) = o { o.shut(); self.layout() } }
    pub fn ask_orb(self: &Rc<Self>, text: &str) { if self.orb.borrow().is_none() { self.toggle_orb() } let o = self.orb.borrow().clone(); if let Some(o) = o { o.send_about("Explain this:", text) } }

    // ---------- reacting to changes elsewhere ----------

    pub fn hear(self: &Rc<Self>, e: &Event) {
        let profile = || self.tabs.borrow().iter().find_map(|t| t.core()).and_then(|v| env::profile(&v).ok());
        match e {
            Event::Theme => { self.colour_frame(true); if let Some(p) = profile() { env::apply_settings(&p, self.private) } if let Some(o) = &*self.orb.borrow() { o.redraw(); o.retint() } popup::redraw_all() } Event::Bookmarks => self.layout(), Event::Downloads => { self.redraw(); if let Some(p) = &*self.downloads_panel.borrow() { p.redraw() } } Event::EngineLost => self.engine_lost(), Event::Update => self.layout(),
            Event::Setting(k) => { if k == "zoom" || k == "pageZoom" { let l = self.tabs.borrow().clone(); for t in l { t.fit_zoom() } popup::redraw_all() } if ["tracking", "savePasswords", "autofill", "downloadPath"].contains(&k.as_str()) && let Some(p) = profile() { env::apply_settings(&p, self.private) } if k.starts_with("shield") && !self.private && let Some(p) = profile() { exec::spawn(shield::sync(p)) } if k == "siteTint" { self.colour_frame(false) } if k.starts_with("ai") && let Some(o) = &*self.orb.borrow() { o.redraw() } if k != "window" { self.layout() } }
        }
    }

    // ---------- closing ----------

    pub fn close(self: &Rc<Self>) {
        if self.closing.get() { return } let running: i32 = self.tabs.borrow().iter().chain(self.orphans.borrow().iter()).map(|t| t.downloads.get()).sum();
        if running > 0 && !self.sure.get() && (app::count() == 1 || self.private) {
            if popup::dialog_open() { return } let w = self.clone(); let one = running == 1; let text = format!("{} still running. Closing now will stop {}.", if one { "A download is".into() } else { format!("{running} downloads are") }, if one { "it" } else { "them" });
            return exec::spawn(async move { if dialogs::ask(w.hwnd(), w.private, "Stop downloading?", &text, &[("Close anyway", false), ("Keep downloading", true)]).await == Some("Close anyway") { w.sure.set(true); w.close() } else { app::stay_open() } })
        }
        self.closing.set(true); popup::close_all(); self.address.drop_edit(); app::closing(self); self.close_orb(); for t in self.tabs.take().iter().chain(self.orphans.take().iter()) { t.dispose() } self.active.take(); self.notice.take(); let s = self.surface(); s.close();
    }
}

/// Where a new window goes, in pixels. Never larger than the screen, and never with the title bar out of reach: high display scaling leaves less room than it seems.
fn place(_private: bool) -> ((i32, i32, i32, i32), bool) {
    let k = unsafe { GetDpiForSystem() } as f64 / 96.0; let mut r = RECT::default(); let _ = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&raw mut r).cast()), Default::default()) }; let (l, t, ww, wh) = (r.left as f64 / k, r.top as f64 / k, (r.right - r.left) as f64 / k, (r.bottom - r.top) as f64 / k); let px = |x: f64, y: f64, w: f64, h: f64| ((x * k).round() as i32, (y * k).round() as i32, (w * k).round() as i32, (h * k).round() as i32);
    let (w, h) = ((ww * 0.94).clamp(420.0, 1240.0), (wh * 0.92).clamp(320.0, 820.0)); let s = settings::cur().window.clone(); let Some(s) = s.filter(|s| s.len() >= 5) else { return (px(l + ((ww - w) / 2.0).max(0.0), t + ((wh - h) / 2.0).max(0.0), w, h), false) };
    let m = |i| unsafe { GetSystemMetrics(i) } as f64 / k; let (sl, st, sw, sh) = (m(SM_XVIRTUALSCREEN), m(SM_YVIRTUALSCREEN), m(SM_CXVIRTUALSCREEN), m(SM_CYVIRTUALSCREEN)); let off = app::count() as f64 * 28.0; let (mut x, mut y, w, h) = (s[0] + off, s[1] + off, s[2].min(sw).max(420.0), s[3].min(sh).max(320.0));
    let seen = (x + w).min(sl + sw) - x.max(sl); if seen < 200.0 || y < st || y + 40.0 > st + sh { x = x.min(sl + sw - w).max(sl); y = y.min(st + sh - h).max(st) } (px(x, y, w, h), s[4] == 1.0)
}

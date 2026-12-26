//! Panels, menus and hints that float over the page and close when you click elsewhere.
use super::gfx::{Rect, font, layout, Align};
use super::surface::{El, Role, Surface, Ui};
use super::theme;
use crate::exec::{self, Timer};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Place { /** Under a control, lined up with its left edge. */ Left, /** Under a control, lined up with its right edge. */ Right, /** Beside a menu. */ Side, /** Centred near the bottom of a box. */ Bottom, /** Centred in a box. */ Middle }
#[derive(Clone, Copy, PartialEq)]
pub enum Kind { Panel, Menu, /** Never takes clicks or closes by itself. */ Note, /** Belongs to a text box, which decides when it closes. */ List, Dialog }

pub struct Popup { pub surface: Rc<Surface>, kind: Kind, place: Place, anchor: Cell<RECT>, /** The control that opened it: window and name. */ from: (isize, String), closed: RefCell<Option<Box<dyn FnOnce()>>>, pub keys: RefCell<Option<Rc<dyn Fn(u16) -> bool>>>, shown: Cell<bool>, pub holds: Cell<bool>, /** How far it still has to slide, in units. */ slide: Cell<f32> }

thread_local! { static OPEN: RefCell<Vec<Rc<Popup>>> = const { RefCell::new(vec![]) }; static WATCH: Cell<bool> = const { Cell::new(false) }; static LAST: RefCell<Option<(isize, String, std::time::Instant)>> = const { RefCell::new(None) }; static TIP: RefCell<Option<Rc<Popup>>> = const { RefCell::new(None) }; static TOAST: RefCell<Option<(Rc<Popup>, Timer)>> = const { RefCell::new(None) }; }

impl Popup {
    /// `width` is a first guess; the content says what it needs while drawing.
    pub fn open(owner: HWND, private: bool, kind: Kind, place: Place, anchor: RECT, from: (HWND, &str), draw: impl Fn(&mut Ui) + 'static) -> Option<Rc<Self>> {
        let ex = WS_EX_TOOLWINDOW | if kind == Kind::Dialog { Default::default() } else { WS_EX_NOACTIVATE } | if kind == Kind::Note { WS_EX_TRANSPARENT } else { Default::default() } | if kind == Kind::List { Default::default() } else { WS_EX_LAYERED };
        let hook = move |h: HWND, m: u32, w: WPARAM, _l: LPARAM| match m {
            WM_MOUSEACTIVATE if kind != Kind::Dialog && !has_box(h) => Some(LRESULT(MA_NOACTIVATE as isize)),
            WM_ACTIVATE if w.0 & 0xFFFF == 0 && kind == Kind::Panel => { exec::post(move || { let to = unsafe { GetForegroundWindow() }; if to != h && OPEN.with(|o| !o.borrow().iter().any(|p| p.surface.hwnd() == to)) { close_from(h) } }); None }
            _ => None,
        };
        let s = Surface::new(Some(owner), "", WS_POPUP | WS_CLIPCHILDREN, ex, (anchor.left, anchor.bottom, 10, 10), private, Some(Box::new(hook)), draw)?; s.raised.set(true); let h = s.hwnd(); let p = theme::palette(private);
        unsafe { let round = 2i32; let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), 4); let line = p.line.colorref(); let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, (&raw const line).cast(), 4); if kind != Kind::List { let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA); } }
        let p = Rc::new(Self { surface: s.clone(), kind, place, anchor: Cell::new(anchor), from: (from.0.0 as isize, from.1.into()), closed: Default::default(), keys: Default::default(), shown: Cell::new(false), holds: Cell::new(false), slide: Cell::new(0.0) });
        let me = Rc::downgrade(&p); *s.changed.borrow_mut() = Some(Rc::new(move |_, _| if let Some(p) = me.upgrade() { p.fit() }));
        if kind != Kind::Note { OPEN.with(|o| o.borrow_mut().push(p.clone())); watch() } Some(p)
    }
    /// Draws once to learn the size, then shows it.
    pub fn show(self: &Rc<Self>) { let k = self.surface.scale(); let _ = unsafe { SetWindowPos(self.surface.hwnd(), None, 0, 0, (400.0 * k) as i32, (300.0 * k) as i32, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW) }; self.surface.render(); self.come_in(); self.fit(); let _ = unsafe { ShowWindow(self.surface.hwnd(), if self.kind == Kind::Dialog { SW_SHOW } else { SW_SHOWNOACTIVATE }) }; self.shown.set(true) }
    fn solid(&self, k: f32) { let _ = unsafe { SetLayeredWindowAttributes(self.surface.hwnd(), COLORREF(0), (k.clamp(0.0, 1.0) * 255.0) as u8, LWA_ALPHA) }; }
    /// Fades and slides into place. The address bar's list doesn't, because it opens while someone is typing.
    fn come_in(self: &Rc<Self>) {
        if self.kind == Kind::List || !super::surface::motion() { return } let (far, ms) = match (self.kind, self.place) { (Kind::Note, Place::Left) => (0.0, 110.0), (_, Place::Bottom | Place::Middle) => (12.0, 220.0), (_, Place::Side) => (0.0, 110.0), _ => (-8.0, 170.0) };
        self.slide.set(far); self.solid(0.0); let (me, start) = (Rc::downgrade(self), std::time::Instant::now()); *self.surface.tick.borrow_mut() = Some(Rc::new(move || {
            let Some(p) = me.upgrade().filter(|p| p.is_open()) else { return false }; let t = (start.elapsed().as_secs_f32() * 1000.0 / ms).min(1.0); p.solid(t * 1.7); if far != 0.0 { p.slide.set(far * (1.0 - t).powi(4)); p.settle(); } t < 1.0
        })); self.surface.next_frame()
    }
    /// Fades away, then closes.
    fn go_out(self: &Rc<Self>) {
        if !super::surface::motion() { return self.close() } let (me, start) = (self.clone(), std::time::Instant::now()); *self.surface.tick.borrow_mut() = Some(Rc::new(move || { if !me.is_open() { return false } let t = start.elapsed().as_secs_f32() / 0.16; me.solid(1.0 - t); if t >= 1.0 { let p = me.clone(); exec::post(move || p.close()) } t < 1.0 })); self.surface.next_frame()
    }
    fn fit(&self) { if self.settle() { self.surface.redraw() } }
    fn settle(&self) -> bool {
        if !self.surface.alive() { return false } let Some((w, h)) = self.surface.wanted() else { return false }; let k = self.surface.scale(); let (w, h) = ((w * k).ceil() as i32, (h * k).ceil() as i32); let a = self.anchor.get(); let g = |v: f32| (v * k).round() as i32;
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() }; let _ = unsafe { GetMonitorInfoW(MonitorFromRect(&a, MONITOR_DEFAULTTONEAREST), &mut i) }; let m = i.rcWork; let h = h.min(m.bottom - m.top - g(16.0));
        let (mut x, mut y) = match self.place { Place::Left => (a.left, a.bottom + g(5.0)), Place::Right => (a.right - w, a.bottom + g(5.0)), Place::Side => (if a.right + w > m.right { a.left - w + g(4.0) } else { a.right - g(4.0) }, a.top - g(5.0)), Place::Bottom => ((a.left + a.right - w) / 2, a.bottom - h - g(24.0)), Place::Middle => ((a.left + a.right - w) / 2, (a.top + a.bottom - h) / 2) };
        if matches!(self.place, Place::Left | Place::Right) && y + h > m.bottom && a.top - h - g(5.0) >= m.top { y = a.top - h - g(5.0) } x = x.clamp(m.left, (m.right - w).max(m.left)); y = y.clamp(m.top, (m.bottom - h).max(m.top));
        let _ = unsafe { SetWindowPos(self.surface.hwnd(), None, x, y + g(self.slide.get()), w, h, SWP_NOZORDER | SWP_NOACTIVATE) }; true
    }
    pub fn on_closed(&self, f: impl FnOnce() + 'static) { *self.closed.borrow_mut() = Some(Box::new(f)) }
    pub fn is_open(&self) -> bool { self.surface.alive() }
    pub fn redraw(&self) { self.surface.redraw() }
    pub fn move_to(&self, a: RECT) { if self.anchor.get() != a { self.anchor.set(a); self.fit() } }
    pub fn close(&self) {
        if !self.surface.alive() { return } let h = self.surface.hwnd(); OPEN.with(|o| o.borrow_mut().retain(|p| p.surface.hwnd() != h));
        // a menu opened from here goes too
        let kids: Vec<_> = OPEN.with(|o| o.borrow().iter().filter(|p| p.from.0 == h.0 as isize).cloned().collect()); for k in kids { k.close() }
        self.surface.close(); let f = self.closed.borrow_mut().take(); if let Some(f) = f { f() }
    }
}
fn has_box(h: HWND) -> bool { unsafe { FindWindowExW(Some(h), None, windows::core::w!("EDIT"), None).is_ok_and(|e| !e.is_invalid()) } }
fn close_from(h: HWND) { let p = OPEN.with(|o| o.borrow().iter().find(|p| p.surface.hwnd() == h).cloned()); if let Some(p) = p && !p.holds.get() { p.close() } }

/// The last thing opened gets the keyboard first.
pub fn key(k: u16) -> bool {
    let top = OPEN.with(|o| o.borrow().iter().rev().find(|p| p.kind != Kind::List).cloned()); let Some(p) = top else { return false }; let f = p.keys.borrow().clone(); if let Some(f) = f && f(k) { return true }
    if k == VK_ESCAPE.0 { p.close(); return true }
    if p.kind != Kind::Menu { let s = &p.surface; if k == VK_TAB.0 { let back = super::input::shift(); if !s.step_focus(back) { s.set_focus(None, false); s.step_focus(back); } return true } if (k == VK_RETURN.0 || k == VK_SPACE.0) && super::input::focused().is_none() { return s.press_focused() } }
    p.kind == Kind::Menu
}
/// Whether anything with choices in it is open.
pub fn busy() -> bool { OPEN.with(|o| o.borrow().iter().any(|p| p.kind != Kind::Note)) }
pub fn dialog_open() -> bool { OPEN.with(|o| o.borrow().iter().any(|p| p.kind == Kind::Dialog)) }
/// Closes everything except dialogs, which need an answer.
pub fn close_all() { let all: Vec<_> = OPEN.with(|o| o.borrow().iter().filter(|p| !matches!(p.kind, Kind::Dialog | Kind::List)).cloned().collect()); for p in all.iter().rev() { p.close() } hide_tip() }
pub fn redraw_all() { OPEN.with(|o| for p in o.borrow().iter() { p.redraw() }) }
/// Closes menus only, so a panel that offered one stays.
pub fn close_menus() { let all: Vec<_> = OPEN.with(|o| o.borrow().iter().filter(|p| p.kind == Kind::Menu).cloned().collect()); for p in all.iter().rev() { p.close() } }
/// A mouse button went down in one of our windows: close what isn't part of it.
pub fn pressed_in(h: HWND) {
    let root = unsafe { GetAncestor(h, GA_ROOT) }; let all: Vec<_> = OPEN.with(|o| o.borrow().iter().filter(|p| matches!(p.kind, Kind::Panel | Kind::Menu)).cloned().collect()); let mut keep = root.0 as isize; let mut kept = vec![];
    while let Some(p) = all.iter().find(|p| p.surface.hwnd().0 as isize == keep) { kept.push(keep); keep = p.from.0 }
    for p in all.iter().rev() { if !kept.contains(&(p.surface.hwnd().0 as isize)) { LAST.with(|l| *l.borrow_mut() = Some((p.from.0, p.from.1.clone(), std::time::Instant::now()))); p.close() } }
}
/// Pressing the button that opened a panel closes the panel; letting go shouldn't open it again.
pub fn was_just_closed_by(h: HWND, id: &str) -> bool { LAST.with(|l| l.borrow_mut().take()).is_some_and(|(w, i, t)| w == h.0 as isize && i == id && t.elapsed().as_millis() < 600) }
/// Pages run in another program, which doesn't tell us about clicks, so while something is open we look at the mouse ourselves.
fn watch() {
    if WATCH.replace(true) { return } fn look() {
        let open: Vec<_> = OPEN.with(|o| o.borrow().iter().filter(|p| matches!(p.kind, Kind::Panel | Kind::Menu)).cloned().collect()); if open.is_empty() { WATCH.set(false); return }
        if [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0) { let mut p = POINT::default(); let h = unsafe { let _ = GetCursorPos(&mut p); WindowFromPoint(p) }; let mut pid = 0; unsafe { GetWindowThreadProcessId(h, Some(&mut pid)); } if pid != std::process::id() && !open.iter().any(|p| p.holds.get()) { close_all() } }
        exec::after(40, look);
    } exec::after(40, look);
}

fn note(owner: HWND, private: bool, place: Place, a: RECT, text: String, role: Role, max: f32) -> Option<Rc<Popup>> {
    let p = Popup::open(owner, private, Kind::Note, place, a, (HWND::default(), ""), move |ui| {
        let (px, py) = if role == Role::Tip { (10.0, 7.0) } else { (15.0, 10.0) }; let mut y = py; let mut wide = 0f32; let many = text.contains('\n') && role == Role::Tip;
        for (n, l) in text.split('\n').enumerate() { let f = font(if role == Role::Tip { 12.0 } else { 13.0 }); let t = layout(l, if many && n == 0 { f.bold() } else { f }, max, true, Align::Left); let (w, h) = t.size(); let c = if many && n > 0 { ui.p.text2 } else { ui.p.text }; ui.draw_text(px, y, &t, c); y += h + 2.0; wide = wide.max(w) }
        ui.want(wide + 2.0 * px, y - 2.0 + py); let r = Rect::new(0.0, 0.0, wide + 2.0 * px, y + py); ui.add(El { id: "note".into(), rect: r, role, name: text.replace('\n', ", "), ..Default::default() })
    })?; p.show(); Some(p)
}
pub fn show_tip(s: &Rc<Surface>, e: &El) { hide_tip(); let root = unsafe { GetAncestor(s.hwnd(), GA_ROOT) }; let t = note(root, s.private, Place::Left, s.to_screen(e.rect), e.tip.clone(), Role::Tip, 340.0); TIP.with(|x| *x.borrow_mut() = t) }
pub fn hide_tip() { if let Some(t) = TIP.with(|x| x.borrow_mut().take()) { t.close() } }
/// A short message at the bottom of the page that goes away by itself.
pub fn toast(owner: HWND, private: bool, over: RECT, text: &str) {
    if let Some((p, t)) = TOAST.with(|x| x.borrow_mut().take()) { t.cancel(); p.close() }
    if let Some(p) = note(owner, private, Place::Bottom, over, text.into(), Role::Text, 420.0) { super::uia::announce(&p.surface, text); let t = exec::after(3200, || if let Some((p, _)) = TOAST.with(|x| x.borrow_mut().take()) { p.go_out() }); TOAST.with(|x| *x.borrow_mut() = Some((p, t))) }
}

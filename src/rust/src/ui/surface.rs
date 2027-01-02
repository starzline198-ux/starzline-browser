//! One area of a window that we draw ourselves.
//!
//! A drawing routine runs whenever something changed. As it draws, it lists its controls. That one list is then used for
//! the mouse, the keyboard and screen readers, so they can't disagree with what's on screen.
use super::gfx::{Align, Canvas, Font, Pen, Rect, Text, font, layout, measure};
use super::theme::{self, Color, Palette};
use super::{clock, input, popup, uia};
use crate::exec::{self, Timer};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

/// A maximized window that covers the whole screen looks like a full-screen game to Windows, which then keeps a taskbar that hides itself away.
/// So a thin strip is left free at the edges where such a bar is waiting, as other programs do. `inside` is where the window's contents are about to go.
pub fn spare_hidden_taskbar(inside: &mut RECT) { unsafe {
    use windows::Win32::UI::Shell::{ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, APPBARDATA, SHAppBarMessage}; const STRIP: i32 = 2;
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() }; if !GetMonitorInfoW(MonitorFromRect(inside, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() { return } let r = m.rcMonitor;
    let waits = |edge: u32| { let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, uEdge: edge, rc: r, ..Default::default() }; SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut d) != 0 };
    if waits(ABE_BOTTOM) { inside.bottom = inside.bottom.min(r.bottom - STRIP) } if waits(ABE_TOP) { inside.top = inside.top.max(r.top + STRIP) } if waits(ABE_LEFT) { inside.left = inside.left.max(r.left + STRIP) } if waits(ABE_RIGHT) { inside.right = inside.right.min(r.right - STRIP) }
} }

pub type Act = Rc<dyn Fn()>;
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Role { #[default] Button, Tab, Tabs, Text, Edit, Item, Tip }

/// One control, or one piece of text a screen reader should know about.
#[derive(Clone, Default)]
pub struct El {
    pub id: String, pub rect: Rect, pub role: Role, pub name: String,
    /// A fuller name for screen readers than the one written on it.
    pub say: String,
    pub auto: &'static str, pub status: &'static str, pub help: String,
    pub off: bool, pub selected: bool, pub focusable: bool, pub opens: bool,
    pub click: Option<Act>, pub middle: Option<Act>, pub right: Option<Act>, pub double: Option<Act>,
    /// Called as soon as the button goes down, with the place inside the control.
    pub press: Option<Rc<dyn Fn(f32)>>,
    pub edit: Option<Rc<input::Edit>>, pub value: String,
    /// Shown after resting on it. The first of several lines is the heading.
    pub tip: String, pub text_cursor: bool, pub hand: bool, /// Keeps the arrow where buttons get a finger, for things that can be dragged.
    pub arrow: bool, /** Can be dragged left and right. */ pub sideways: bool,
    /// When it came up under the pointer by itself. A click meant for something else just before then doesn't count.
    pub since: Option<Instant>,
}
const TOO_SOON: std::time::Duration = std::time::Duration::from_millis(600);
impl El { fn live(&self) -> bool { self.click.is_some() || self.press.is_some() || self.middle.is_some() || self.right.is_some() || !self.tip.is_empty() || self.text_cursor } }

#[derive(Clone, Copy)]
struct Anim { from: f32, to: f32, start: Instant, ms: f32, /** How fast it was already going, so a change of mind halfway isn't a jolt. */ speed: f32 }
impl Anim {
    /// A spring that settles without swinging past: where it is, and how fast it's going.
    fn at(&self) -> (f32, f32) {
        const W: f32 = 8.5; let t = if self.ms <= 0.0 { 1.0 } else { self.start.elapsed().as_secs_f32() * 1000.0 / self.ms }; if t >= 1.0 { return (self.to, 0.0) } let a = self.from - self.to; let b = self.speed + W * a; let e = (-W * t).exp(); (self.to + (a + b * t) * e, (b - W * (a + b * t)) * e)
    }
    fn moving(&self) -> bool { self.start.elapsed().as_secs_f32() * 1000.0 < self.ms }
}
/// Whether the person has animations switched on in Windows.
pub fn motion() -> bool { let mut on = windows::core::BOOL(1); let _ = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), Default::default()) }; on.as_bool() }

#[derive(Default)]
struct State { els: Vec<El>, hot: Option<String>, down: Option<String>, focus: Option<String>, ring: bool, anims: HashMap<String, Anim>, tip: Option<Timer>, tracking: bool, want: Option<(f32, f32)> }

/// A box in whole pixels.
fn pixels(r: Rect, k: f32) -> RECT { let g = |v: f32| (v * k).round() as i32; RECT { left: g(r.x), top: g(r.y), right: g(r.right()), bottom: g(r.bottom()) } }
type Draw = Box<dyn Fn(&mut Ui)>;
type Hook = Box<dyn Fn(HWND, u32, WPARAM, LPARAM) -> Option<LRESULT>>;
pub struct Surface {
    pub me: Weak<Surface>, hwnd: Cell<HWND>, pub private: bool, draw: Draw, hook: RefCell<Option<Hook>>, st: RefCell<State>, canvas: RefCell<Canvas>, /** Areas further down that are drawn too, each with a picture of its own, so there needn't be one of the whole window. The drawing routine is told which it's in. */ pub parts: RefCell<Vec<Rect>>, canvases: RefCell<Vec<Canvas>>,
    /// How far down the drawing goes, in units. The rest of the window belongs to the page. None is all of it.
    pub extent: Cell<Option<f32>>, /// Buttons here show a finger, as on a website. The toolbar and menus keep the arrow, as in Chrome.
    pub finger: Cell<bool>, pub raised: Cell<bool>, pub changed: RefCell<Option<Rc<dyn Fn(f32, f32)>>>, pub wheel: RefCell<Option<Rc<dyn Fn(f32, f32)>>>, pub drag: RefCell<Option<Rc<dyn Fn(f32, f32, bool)>>>, /// Told where the button went down, and whether it was a double click.
    pub grab: RefCell<Option<Rc<dyn Fn(f32, f32, bool)>>>, /** How far down the button was last pressed. */ pub pressed: Cell<f32>, frames: Cell<bool>, wants: Cell<bool>, /// Moves the window itself, once a frame, for as long as it says there's more to do.
    pub tick: RefCell<Option<Rc<dyn Fn() -> bool>>>,
}

const CLASS: PCWSTR = w!("Starzline");
fn register() {
    thread_local! { static DONE: Cell<bool> = const { Cell::new(false) }; } if DONE.replace(true) { return }
    unsafe { RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, style: CS_DBLCLKS, lpfnWndProc: Some(proc), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() }); }
}

impl Surface {
    pub fn new(parent: Option<HWND>, title: &str, style: WINDOW_STYLE, ex: WINDOW_EX_STYLE, at: (i32, i32, i32, i32), private: bool, hook: Option<Hook>, draw: impl Fn(&mut Ui) + 'static) -> Option<Rc<Self>> {
        register();
        let s = Rc::new_cyclic(|me| Self { me: me.clone(), hwnd: Cell::new(HWND::default()), private, draw: Box::new(draw), hook: RefCell::new(hook), st: Default::default(), canvas: Default::default(), parts: Default::default(), canvases: Default::default(), extent: Cell::new(None), raised: Cell::new(false), changed: Default::default(), wheel: Default::default(), drag: Default::default(), grab: Default::default(), finger: Default::default(), pressed: Cell::new(0.0), frames: Cell::new(false), wants: Cell::new(false), tick: Default::default() });
        let h = unsafe { CreateWindowExW(ex, CLASS, &HSTRING::from(title), style, at.0, at.1, at.2, at.3, parent, None, None, Some(Rc::into_raw(s.clone()).cast())) }; // the window owns this reference until it's destroyed
        h.is_ok().then_some(s)
    }
    pub fn hwnd(&self) -> HWND { self.hwnd.get() }
    pub fn alive(&self) -> bool { !self.hwnd.get().is_invalid() }
    pub fn scale(&self) -> f32 { let d = unsafe { GetDpiForWindow(self.hwnd.get()) }; if d == 0 { 1.0 } else { d as f32 / 96.0 } }
    pub fn size(&self) -> (f32, f32) { let mut r = RECT::default(); let _ = unsafe { GetClientRect(self.hwnd.get(), &mut r) }; let k = self.scale(); (r.right as f32 / k, r.bottom as f32 / k) }
    pub fn redraw(&self) { if self.alive() { let _ = unsafe { InvalidateRect(Some(self.hwnd.get()), None, false) }; } }
    pub fn close(&self) { if self.alive() { let _ = unsafe { DestroyWindow(self.hwnd.get()) }; } }
    pub fn els(&self) -> Vec<El> { self.st.borrow().els.clone() }
    pub fn el(&self, id: &str) -> Option<El> { self.st.borrow().els.iter().find(|e| e.id == id).cloned() }
    pub fn focused(&self) -> Option<String> { self.st.borrow().focus.clone() }
    /// Shows the pointer that suits what's under the mouse.
    fn point_with(&self) { let e = self.hot().and_then(|i| self.el(&i)); let c = match e { Some(e) if e.text_cursor => IDC_IBEAM, Some(e) if e.sideways => IDC_SIZEWE, Some(e) if !e.arrow && !e.off && (e.hand || self.finger.get() && e.click.is_some()) => IDC_HAND, _ => IDC_ARROW }; unsafe { if let Ok(c) = LoadCursorW(None, c) { SetCursor(Some(c)); } } }
    pub fn hot(&self) -> Option<String> { self.st.borrow().hot.clone() }
    /// Treats a control as the one being held down, or lets go of it. For a tab that has moved to another window with the button still down.
    pub fn hold(&self, id: Option<String>) { self.st.borrow_mut().down = id }
    pub fn wanted(&self) -> Option<(f32, f32)> { self.st.borrow().want }
    /// Screen pixels of a box in our units.
    pub fn to_screen(&self, r: Rect) -> RECT {
        let k = self.scale(); let mut p = POINT { x: (r.x * k).round() as i32, y: (r.y * k).round() as i32 }; let _ = unsafe { ClientToScreen(self.hwnd.get(), &mut p) };
        RECT { left: p.x, top: p.y, right: p.x + (r.w * k).round() as i32, bottom: p.y + (r.h * k).round() as i32 }
    }
    fn at(&self, l: LPARAM) -> (f32, f32) { let k = self.scale(); ((l.0 & 0xFFFF) as i16 as f32 / k, ((l.0 >> 16) & 0xFFFF) as i16 as f32 / k) }
    pub fn hit(&self, x: f32, y: f32) -> Option<El> { self.st.borrow().els.iter().rev().find(|e| e.live() && e.rect.has(x, y)).cloned() }

    /// Runs the drawing routine and keeps the result ready to be put on screen.
    pub fn render(&self) {
        let h = self.hwnd.get(); let mut r = RECT::default(); let _ = unsafe { GetClientRect(h, &mut r) }; let k = self.scale(); let (w, full) = (r.right as f32 / k, r.bottom as f32 / k);
        let high = self.extent.get().map_or(r.bottom, |e| ((e * k).round() as i32).min(r.bottom)); if r.right <= 0 || high <= 0 { return }
        let (anims, hot, down, focus) = { let mut s = self.st.borrow_mut(); (std::mem::take(&mut s.anims), s.hot.clone(), s.down.clone(), if s.ring { s.focus.clone() } else { None }) };
        let p = theme::palette(self.private); let motion = motion(); let Ok(mut canvas) = self.canvas.try_borrow_mut() else { return };
        let (dpi, back) = ((k * 96.0).round() as u32, if self.raised.get() { p.raised } else { p.surface }); let out = canvas.frame(r.right, high, dpi, back, |pen| {
            let mut ui = Ui { part: 0, pen, p, w, h: full, scale: k, els: vec![], anims, hot: hot.clone(), down: down.clone(), focus: focus.clone(), motion, moving: false, want: None, clip: vec![] }; (self.draw)(&mut ui); (ui.els, ui.anims, ui.moving, ui.want)
        });
        let Some((mut els, mut anims, mut moving, want)) = out else { return }; drop(canvas);
        let parts = self.parts.borrow().clone(); let Ok(mut more) = self.canvases.try_borrow_mut() else { return }; more.resize_with(parts.len(), Canvas::default);
        for (n, (c, a)) in more.iter_mut().zip(&parts).enumerate() {
            let q = pixels(*a, k); let kept = std::mem::take(&mut anims);
            if let Some((e, a, m)) = c.frame_at((q.left as f32 / k, q.top as f32 / k), q.right - q.left, q.bottom - q.top, dpi, back, |pen| { let mut ui = Ui { part: n + 1, pen, p, w, h: full, scale: k, els: vec![], anims: kept, hot: hot.clone(), down: down.clone(), focus: focus.clone(), motion, moving: false, want: None, clip: vec![] }; (self.draw)(&mut ui); (ui.els, ui.anims, ui.moving) }) { els.extend(e); anims = a; moving |= m }
        } drop(more);
        let changed = { let mut s = self.st.borrow_mut(); let changed = s.els.len() != els.len() || s.els.iter().zip(&els).any(|(a, b)| a.id != b.id); s.els = els; s.anims = anims; let grew = want.is_some() && want != s.want; s.want = want; (changed, grew) };
        if changed.0 { uia::structure_changed(self) }
        if changed.1 && let (Some(f), Some((w, h))) = (self.changed.borrow().clone(), want) { exec::post(move || f(w, h)) }
        if moving { self.wants.set(true); self.next_frame() }
    }
    pub fn next_frame(&self) { if !self.frames.replace(true) { clock::next(self.hwnd.get()) } }
    fn paint(&self) { unsafe {
        let h = self.hwnd.get(); self.render(); let mut ps = PAINTSTRUCT::default(); let dc = BeginPaint(h, &mut ps); self.canvas.borrow().paint(dc);
        if let Some(e) = self.extent.get() { let mut r = RECT::default(); let _ = GetClientRect(h, &mut r); r.top = (e * self.scale()).round() as i32; for (c, a) in self.canvases.borrow().iter().zip(self.parts.borrow().iter()) { let q = pixels(*a, self.scale()); c.paint_at(dc, q.left, q.top); ExcludeClipRect(dc, q.left, q.top, q.right, q.bottom); } if r.top < r.bottom { let b = CreateSolidBrush(COLORREF(theme::palette(self.private).surface.colorref())); FillRect(dc, &r, b); let _ = DeleteObject(b.into()); } }
        let _ = EndPaint(h, &ps);
    } }

    // ---------- mouse ----------

    pub fn set_hot(&self, id: Option<String>) {
        let was = { let mut s = self.st.borrow_mut(); if s.hot == id { return } if let Some(t) = s.tip.take() { t.cancel() } std::mem::replace(&mut s.hot, id.clone()) }; let _ = was; popup::hide_tip(); self.redraw();
        if let Some(e) = id.as_ref().and_then(|i| self.el(i)) && !e.tip.is_empty() {
            let me = self.me.clone(); let t = exec::after(if e.role == Role::Tab { 500 } else { 700 }, move || if let Some(s) = me.upgrade() && s.alive() && s.hot().as_deref() == Some(&e.id) && let Some(e) = s.el(&e.id) { popup::show_tip(&s, &e) }); self.st.borrow_mut().tip = Some(t);
        }
    }
    fn mouse(self: &Rc<Self>, m: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let (x, y) = self.at(l); let h = self.hwnd.get();
        match m {
            WM_MOUSEMOVE => {
                if !std::mem::replace(&mut self.st.borrow_mut().tracking, true) { let _ = unsafe { TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }) }; }
                if w.0 & 1 != 0 && let Some(f) = self.drag.borrow().clone() { f(x, y, false) }
                let was = self.hot(); self.set_hot(self.hit(x, y).filter(|e| !e.off || !e.tip.is_empty()).map(|e| e.id));
                // Windows asks which pointer to show before saying the mouse has moved, so without this it's one step behind
                if w.0 & 1 == 0 && self.hot() != was { self.point_with() }
            }
            // tests run on a screen the real pointer is never on, so Windows says it left straight away
            WM_MOUSELEAVE if cfg!(debug_assertions) && std::env::var_os("STARZLINE_TEST_HOVER").is_some() => {}
            WM_MOUSELEAVE => { self.st.borrow_mut().tracking = false; self.set_hot(None) }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                self.pressed.set(y);
                popup::hide_tip(); popup::pressed_in(h); let e = self.hit(x, y); if e.as_ref().is_some_and(|e| e.since.is_some_and(|t| t.elapsed() < TOO_SOON)) { return Some(LRESULT(0)) } { let mut s = self.st.borrow_mut(); if let Some(t) = s.tip.take() { t.cancel() } s.ring = false; s.down = e.as_ref().filter(|e| !e.off).map(|e| e.id.clone()) } self.redraw(); let g = self.grab.borrow().clone(); if g.is_some() || e.as_ref().is_some_and(|e| !e.off) { unsafe { SetCapture(h); } } if let Some(f) = g { f(x, y, m == WM_LBUTTONDBLCLK) }
                if let Some(e) = e.filter(|e| !e.off) { if m == WM_LBUTTONDBLCLK && let Some(f) = &e.double { f(); return Some(LRESULT(0)) } if let Some(f) = &e.press { f(x - e.rect.x) } }
            }
            WM_LBUTTONUP => {
                let down = self.st.borrow_mut().down.take(); let _ = unsafe { ReleaseCapture() }; self.redraw(); let dragged = self.drag.borrow().clone(); if let Some(f) = dragged { f(x, y, true) }
                if let Some(e) = self.hit(x, y) && !e.off && down.as_deref() == Some(&e.id) && !popup::was_just_closed_by(h, &e.id) && let Some(f) = &e.click { f() }
            }
            WM_CAPTURECHANGED if l.0 != h.0 as isize => { if self.st.borrow_mut().down.take().is_some() { self.redraw(); let d = self.drag.borrow().clone(); if let Some(f) = d { f(x, y, true) } } }
            WM_MBUTTONDOWN => { popup::pressed_in(h); if let Some(f) = self.hit(x, y).and_then(|e| e.middle) { f() } }
            WM_RBUTTONDOWN => popup::pressed_in(h),
            WM_RBUTTONUP => if let Some(f) = self.hit(x, y).and_then(|e| e.right) { f() },
            _ => return None,
        }
        Some(LRESULT(0))
    }

    // ---------- keyboard ----------

    pub fn set_focus(&self, id: Option<String>, ring: bool) {
        { let mut s = self.st.borrow_mut(); s.focus = id.clone(); s.ring = ring } self.redraw();
        if let Some(e) = id.and_then(|i| self.el(&i)) { match &e.edit { Some(b) => b.focus(), None => unsafe { let _ = SetFocus(Some(self.hwnd.get())); } } uia::focus_changed(self, &e.id) }
    }
    /// Moves to the next control. False when there are no more in that direction.
    pub fn step_focus(&self, back: bool) -> bool {
        let els: Vec<_> = self.els().into_iter().filter(|e| e.focusable && !e.off).collect(); if els.is_empty() { return false }
        let now = self.st.borrow().focus.clone().and_then(|f| els.iter().position(|e| e.id == f)); let next = match (now, back) { (None, false) => 0, (None, true) => els.len() - 1, (Some(0), true) => return false, (Some(i), true) => i - 1, (Some(i), false) => i + 1 };
        let Some(e) = els.get(next) else { return false }; self.set_focus(Some(e.id.clone()), true); true
    }
    /// Enter or Space on the focused control.
    pub fn press_focused(&self) -> bool { let Some(e) = self.focused().and_then(|f| self.el(&f)) else { return false }; if e.off || e.edit.is_some() { return false } let Some(f) = e.click.or_else(|| e.press.map(|p| Rc::new(move || p(0.0)) as Act)) else { return false }; f(); true }
}

/// One broken message is logged and dropped, so it can't take every tab with it.
extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { crate::exec::guard(|| handle(h, m, w, l)).unwrap_or_else(|| { if m == WM_PAINT { let _ = unsafe { ValidateRect(Some(h), None) }; } LRESULT(0) }) }
fn handle(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { unsafe {
    if m == WM_NCCREATE { let c = &*(l.0 as *const CREATESTRUCTW); let s = c.lpCreateParams as *const Surface; (*s).hwnd.set(h); SetWindowLongPtrW(h, GWLP_USERDATA, s as isize); return DefWindowProcW(h, m, w, l) }
    let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Surface; if p.is_null() { return DefWindowProcW(h, m, w, l) }
    Rc::increment_strong_count(p); let s = Rc::from_raw(p);
    if m == WM_NCDESTROY { if let Ok(k) = s.hook.try_borrow() && let Some(f) = k.as_ref() { f(h, m, w, l); } SetWindowLongPtrW(h, GWLP_USERDATA, 0); uia::gone(h); s.hwnd.set(HWND::default()); { let mut st = s.st.borrow_mut(); if let Some(t) = st.tip.take() { t.cancel() } st.els.clear() } Rc::decrement_strong_count(p); return DefWindowProcW(h, m, w, l) }
    if let Ok(k) = s.hook.try_borrow() && let Some(f) = k.as_ref() && let Some(r) = f(h, m, w, l) { return r }
    if let Some(r) = s.mouse(m, w, l) { return r }
    match m {
        WM_PAINT => { s.paint(); LRESULT(0) }
        WM_PRINTCLIENT => { s.render(); s.canvas.borrow().paint(HDC(w.0 as *mut _)); for (c, a) in s.canvases.borrow().iter().zip(s.parts.borrow().iter()) { let q = pixels(*a, s.scale()); c.paint_at(HDC(w.0 as *mut _), q.left, q.top) } LRESULT(0) }
        WM_ERASEBKGND => LRESULT(1),
        WM_SIZE => { s.redraw(); LRESULT(0) }
        clock::FRAME => { s.frames.set(false); let f = s.tick.borrow().clone(); if let Some(f) = f { if f() { s.next_frame() } else { *s.tick.borrow_mut() = None } } if s.wants.replace(false) && s.alive() { s.redraw(); let _ = UpdateWindow(h); } LRESULT(0) }
        WM_MOUSEWHEEL => { let f = s.wheel.borrow().clone(); if let Some(f) = f { let mut p = POINT { x: (l.0 & 0xFFFF) as i16 as i32, y: ((l.0 >> 16) & 0xFFFF) as i16 as i32 }; let _ = ScreenToClient(h, &mut p); f(p.y as f32 / s.scale(), (w.0 >> 16) as u16 as i16 as f32 / 120.0); return LRESULT(0) } DefWindowProcW(h, m, w, l) }
        WM_SETCURSOR if (l.0 & 0xFFFF) as u32 == HTCLIENT => { s.point_with(); LRESULT(1) }
        WM_COMMAND if l.0 != 0 => { input::notify(HWND(l.0 as *mut _), (w.0 >> 16) as u32); LRESULT(0) }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => input::paint_colours(HWND(l.0 as *mut _), HDC(w.0 as *mut _)).unwrap_or_else(|| DefWindowProcW(h, m, w, l)),
        WM_GETOBJECT => uia::answer(&s, w, l).unwrap_or_else(|| DefWindowProcW(h, m, w, l)),
        _ => DefWindowProcW(h, m, w, l),
    }
} }

/// What a drawing routine works with.
pub struct Ui<'a> { /** 0 for the top of the window, then one for each of the other areas. */ pub part: usize, pub pen: &'a Pen, pub p: Palette, pub w: f32, pub h: f32, pub scale: f32, els: Vec<El>, anims: HashMap<String, Anim>, hot: Option<String>, down: Option<String>, focus: Option<String>, motion: bool, moving: bool, want: Option<(f32, f32)>, clip: Vec<Rect> }
impl Ui<'_> {
    pub fn is_hot(&self, id: &str) -> bool { self.hot.as_deref() == Some(id) }
    /// The control under the pointer, if any.
    pub fn hot(&self) -> &str { self.hot.as_deref().unwrap_or("") }
    pub fn focus(&self) -> &str { self.focus.as_deref().unwrap_or("") }
    pub fn is_down(&self, id: &str) -> bool { self.is_hot(id) && self.down.as_deref() == Some(id) }
    /// The size this content would like its window to be.
    pub fn want(&mut self, w: f32, h: f32) { self.want = Some((w, h)) }
    /// A number that glides to a new value whenever that value changes.
    pub fn glide(&mut self, key: &str, to: f32, ms: f32) -> f32 { self.glide_from(key, to, to, ms) }
    pub fn glide_from(&mut self, key: &str, first: f32, to: f32, ms: f32) -> f32 {
        let ms = if self.motion { ms } else { 0.0 }; let now = Instant::now(); let a = self.anims.entry(key.into()).or_insert(Anim { from: first, to: first, start: now, ms: 0.0, speed: 0.0 });
        if (a.to - to).abs() > 0.01 { let (from, v) = a.at(); *a = Anim { from, to, start: now, ms, speed: if a.ms > 0.0 { v * ms / a.ms } else { 0.0 } } } let v = a.at().0; let v = if (0.0..=1.0).contains(&a.from) && (0.0..=1.0).contains(&a.to) { v.clamp(0.0, 1.0) } else { v }; self.moving |= a.moving(); v
    }
    pub fn jump(&mut self, key: &str, to: f32) { self.anims.insert(key.into(), Anim { from: to, to, start: Instant::now(), ms: 0.0, speed: 0.0 }); }
    pub fn forget(&mut self, keep: impl Fn(&str) -> bool) { self.anims.retain(|k, _| keep(k)) }
    /// Asks for another frame soon, for things that keep moving.
    pub fn again(&mut self) { if self.motion { self.moving = true } }
    pub fn can_move(&self) -> bool { self.motion }

    /// Controls outside the clip can't be clicked, and neither can their hidden parts.
    pub fn clip(&mut self, r: Rect) { self.pen.clip(r); let r = self.clip.last().map_or(r, |c| { let (x, y) = (r.x.max(c.x), r.y.max(c.y)); Rect::new(x, y, r.right().min(c.right()) - x, r.bottom().min(c.bottom()) - y) }); self.clip.push(r) }
    pub fn unclip(&mut self) { self.pen.unclip(); self.clip.pop(); }
    pub fn count(&self) -> usize { self.els.len() }
    pub fn sort_from<K: Ord>(&mut self, from: usize, mut key: impl FnMut(&str) -> K) { self.els[from..].sort_by_key(|e| key(&e.id)) }
    pub fn add(&mut self, mut e: El) {
        if let Some(c) = self.clip.last().copied() { let (x, y) = (e.rect.x.max(c.x), e.rect.y.max(c.y)); let r = Rect::new(x, y, e.rect.right().min(c.right()) - x, e.rect.bottom().min(c.bottom()) - y); if r.w <= 0.0 || r.h <= 0.0 { return } e.rect = r }
        if !e.say.is_empty() { e.name = std::mem::take(&mut e.say) }
        if e.id.is_empty() { e.id = format!("{:?}#{}", e.role, self.els.len()) }
        if self.els.iter().any(|x| x.id == e.id) { e.id = format!("{}#{}", e.id, self.els.len()) } self.els.push(e) // two of the same name would send a screen reader round in circles
    }
    fn ring(&mut self, id: &str, r: Rect, radius: f32) { if self.focus.as_deref() == Some(id) { self.pen.outline(r.inset(-1.0), radius + 1.0, 2.0, self.p.accent) } }

    /// Writes one line, cut short with an ellipsis if it doesn't fit, centred between top and bottom. Says how wide it came out.
    pub fn line(&mut self, s: &str, r: Rect, f: Font, c: Color) -> f32 { let t = layout(s, f, r.w, false, Align::Left); let (w, h) = t.size(); self.pen.text(r.x, r.y + (r.h - h) / 2.0, &t, c); w }
    pub fn line_mid(&mut self, s: &str, r: Rect, f: Font, c: Color) { let t = layout(s, f, r.w, false, Align::Center); self.pen.text(r.x, r.y + (r.h - t.size().1) / 2.0, &t, c) }
    /// Writes a paragraph and says how tall it came out.
    pub fn para(&mut self, s: &str, x: f32, y: f32, w: f32, f: Font, c: Color) -> f32 { let t = layout(s, f, w, true, Align::Left); self.pen.text(x, y, &t, c); let h = t.size().1; self.note(s, Rect::new(x, y, w, h)); h }
    pub fn draw_text(&mut self, x: f32, y: f32, t: &Text, c: Color) { self.pen.text(x, y, t, c) }
    /// Tells screen readers about text that isn't a control.
    pub fn note(&mut self, s: &str, r: Rect) { self.add(El { rect: r, role: Role::Text, name: s.into(), ..Default::default() }) }

    /// A website's icon. Nearly black ones get a light backing in the dark theme, or they'd disappear.
    pub fn site_icon(&self, i: &crate::core::favicons::Picture, r: Rect, k: f32) { if self.p.dark && theme::is_murky(i) { self.pen.fill(r.inset(-1.5), 4.0, theme::Color::of((235, 238, 248)).fade(0.92 * k)) } self.pen.picture(i, r, k) }
    /// Someone's picture in a circle, or the first letter of their name.
    pub fn avatar(&mut self, a: &crate::core::accounts::Account, r: Rect) {
        if let Some(i) = crate::core::accounts::picture(a) { return self.pen.picture(&i, r, 1.0) }
        let c = self.p.accent; self.pen.fill(r, r.w / 2.0, c); let c = self.p.on_accent; self.line_mid(&crate::core::accounts::letter(a), r, font(r.w * 0.48).bold(), c)
    }
    /// A square button with an icon in it, used across the toolbar and panels.
    pub fn icon_button(&mut self, r: Rect, icon: &'static str, size: f32, c: Color, e: El) {
        let id = e.id.clone(); let k = self.glide(&format!("h:{id}"), if self.is_hot(&id) && !e.off { 1.0 } else { 0.0 }, if self.is_hot(&id) { 130.0 } else { 240.0 }); let d = self.glide(&format!("d:{id}"), if self.is_down(&id) { 1.0 } else { 0.0 }, if self.is_down(&id) { 60.0 } else { 240.0 });
        self.pen.fill(r, 8.0, self.p.hover.fade(k).mix(self.p.press, d)); if !icon.is_empty() {
            // it answers the pointer: grows a touch, gives when pressed, and a few move the way they're meant to go
            let mut turn = match icon { "settings" => 60.0 * k, "plus" => 90.0 * k, "rotate-cw" => 35.0 * k, _ => 0.0 }; if id == "Reload" { if icon == "x" { self.jump("spin", -230.0) } else { turn += self.glide("spin", 0.0, 800.0) } }
            let push = match icon { "arrow-left" => -1.5 * k, "arrow-right" => 1.5 * k, _ => 0.0 }; self.pen.icon_turned(icon, Rect { x: r.x + push, ..r }, size * (1.0 + 0.06 * k - 0.14 * d), c.fade(if e.off { 0.32 } else { 1.0 }), turn)
        } self.ring(&id, r, 8.0); self.add(El { rect: r, focusable: true, ..e })
    }
    /// A plain button with words. Returns its width, which depends on them.
    pub fn text_button(&mut self, x: f32, y: f32, h: f32, main: bool, e: El) -> f32 { let w = button_width(&e.name, main); self.wide_button(Rect::new(x, y, w, h), main, false, e); w }
    pub fn wide_button(&mut self, r: Rect, main: bool, left: bool, e: El) {
        let id = e.id.clone(); let hot = self.lit(&id, !e.off); let k = if e.off { 0.45 } else { 1.0 }; let f = if main { font(12.5).bold() } else { font(12.5) }; self.pen.fill(r, 8.0, if main { self.p.accent } else { self.p.hover }.fade(k)); if hot > 0.0 { self.pen.fill(r, 8.0, self.p.hover.fade(hot)) } if self.is_down(&id) { self.pen.fill(r, 8.0, self.p.hover) }
        let c = if main { self.p.on_accent } else { self.p.text }.fade(k); if left { self.line(&e.name, Rect::new(r.x + 13.0, r.y, r.w - 26.0, r.h), f, c); } else { self.line_mid(&e.name, r, f, c) } self.ring(&id, r, 8.0); self.add(El { rect: r, focusable: true, ..e })
    }
    /// How lit a control is because of the pointer: quick to come, slower to go.
    pub fn lit(&mut self, id: &str, on: bool) -> f32 { let hot = on && self.is_hot(id); self.glide(&format!("h:{id}"), if hot { 1.0 } else { 0.0 }, if hot { 110.0 } else { 220.0 }) }
    /// The background of a row in a list or menu.
    pub fn row(&mut self, r: Rect, lit: bool, e: El) { let id = e.id.clone(); if lit { self.pen.fill(r, 8.0, self.p.press) } else { let k = self.lit(&id, !e.off); if k > 0.0 { self.pen.fill(r, 8.0, self.p.hover.fade(k)) } } self.ring(&id, r, 8.0); self.add(El { rect: r, ..e }) }
}
pub fn button_width(s: &str, main: bool) -> f32 { measure(s, if main { font(12.5).bold() } else { font(12.5) }).0 + 27.0 }
/// A control that does something when clicked.
pub fn act(id: impl Into<String>, name: impl Into<String>, f: impl Fn() + 'static) -> El { El { id: id.into(), name: name.into(), click: Some(Rc::new(f)), ..Default::default() } }

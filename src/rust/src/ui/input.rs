//! Text boxes, and small questions about the mouse and keyboard. The boxes are Windows' own, so typing in any language,
//! undo, the clipboard and screen readers work the way they do everywhere else.
use super::gfx::{Rect, gdi_font};
use super::surface::{Act, El, Role, Ui};
use super::theme::Color;
use crate::core::{commands::down, wide};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

fn held(k: VIRTUAL_KEY) -> bool { unsafe { GetAsyncKeyState(k.0 as i32) < 0 } }
/// Ctrl+click and middle-click open links without switching to them, like other browsers.
pub fn open_in_background() -> bool { held(VK_CONTROL) && !held(VK_SHIFT) || unsafe { GetAsyncKeyState(VK_MBUTTON.0 as i32) as u16 & 0x8001 != 0 } }
pub fn ctrl() -> bool { down(VK_CONTROL) }
pub fn shift() -> bool { down(VK_SHIFT) }
pub fn alt() -> bool { down(VK_MENU) }

type OnKey = Rc<dyn Fn(u16) -> bool>;
pub struct Edit {
    hwnd: Cell<HWND>, many: bool, size: f32, scale: Cell<f32>, font: Cell<HFONT>, brush: Cell<HBRUSH>, colours: Cell<Option<(u32, u32, u32)>>, spot: Cell<(i32, i32, i32, i32)>, pub hint: RefCell<String>, quiet: Cell<bool>, held: Cell<u32>, shown: Cell<bool>, caret_off: Cell<bool>,
    pub on_change: RefCell<Option<Act>>, pub on_key: RefCell<Option<OnKey>>, pub on_focus: RefCell<Option<Rc<dyn Fn(bool)>>>, pub on_menu: RefCell<Option<Act>>,
}
thread_local! { static EDITS: RefCell<HashMap<isize, Weak<Edit>>> = RefCell::new(HashMap::new()); }
fn find(h: HWND) -> Option<Rc<Edit>> { EDITS.with(|e| e.borrow().get(&(h.0 as isize)).and_then(Weak::upgrade)) }
/// The box that has the keyboard, if it's one of ours.
pub fn focused() -> Option<Rc<Edit>> { find(unsafe { GetFocus() }) }
/// What a box tells the window it's in.
pub fn notify(h: HWND, code: u32) { if code == EN_CHANGE && let Some(e) = find(h) { let _ = unsafe { InvalidateRect(Some(h), None, false) }; if !e.quiet.get() { let f = e.on_change.borrow().clone(); if let Some(f) = f { f() } } } }
pub fn paint_colours(h: HWND, dc: HDC) -> Option<LRESULT> { let e = find(h)?; let (text, back, _) = e.colours.get()?; unsafe { SetTextColor(dc, COLORREF(text)); SetBkColor(dc, COLORREF(back)); } Some(LRESULT(e.brush.get().0 as isize)) }

/// Windows marks selected text in its own bright blue. This swaps that for a soft tint of the accent, keeping the letters' smooth edges.
fn soften(px: &mut [u32], w: usize, text: u32, back: u32) {
    let part = |c: u32, i: u32| ((c >> (8 * i)) & 255) as f32; let flip = |c: u32| (c & 0xFF00) | (c >> 16 & 255) | (c & 255) << 16; let sys = |i| flip(unsafe { GetSysColor(i) }); let (blue, white) = (sys(COLOR_HIGHLIGHT), sys(COLOR_HIGHLIGHTTEXT)); let (text, back, tint) = (flip(text), flip(back), flip(super::theme::palette(false).accent.colorref()));
    let span: f32 = (0..3).map(|i| (part(white, i) - part(blue, i)).powi(2)).sum(); if span < 1.0 { return } let ground: [f32; 3] = std::array::from_fn(|i| part(back, i as u32) * 0.66 + part(tint, i as u32) * 0.34);
    for row in px.chunks_mut(w) {
        let is = |c: &u32| c & 0xFF_FFFF == blue; let (Some(a), Some(b)) = (row.iter().position(is), row.iter().rposition(is)) else { continue };
        for c in &mut row[a..=b] { let t = ((0..3).map(|i| (part(*c, i) - part(blue, i)) * (part(white, i) - part(blue, i))).sum::<f32>() / span).clamp(0.0, 1.0); *c = (0..3).map(|i| ((ground[i as usize] * (1.0 - t) + part(text, i) * t).round() as u32) << (8 * i)).sum() }
    }
}

impl Edit {
    pub fn new(parent: HWND, name: &str, size: f32, many: bool) -> Option<Rc<Self>> { unsafe {
        let style = WS_CHILD | WINDOW_STYLE(if many { ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN } else { ES_AUTOHSCROLL } as u32);
        let h = CreateWindowExW(Default::default(), w!("EDIT"), &HSTRING::from(name), style, 0, 0, 10, 10, Some(parent), None, None, None).ok()?; let _ = SetWindowTextW(h, w!(""));
        let e = Rc::new(Self { hwnd: Cell::new(h), many, size, scale: Cell::new(0.0), font: Default::default(), brush: Default::default(), colours: Cell::new(None), spot: Default::default(), hint: Default::default(), quiet: Cell::new(false), held: Cell::new(0), shown: Cell::new(false), caret_off: Cell::new(false), on_change: Default::default(), on_key: Default::default(), on_focus: Default::default(), on_menu: Default::default() });
        EDITS.with(|m| m.borrow_mut().insert(h.0 as isize, Rc::downgrade(&e))); let _ = SetWindowSubclass(h, Some(proc), 1, 0); SendMessageW(h, EM_SETLIMITTEXT, Some(WPARAM(1 << 20)), None); Some(e)
    } }
    pub fn hwnd(&self) -> HWND { self.hwnd.get() }
    pub fn text(&self) -> String { unsafe { let mut b = vec![0u16; GetWindowTextLengthW(self.hwnd()) as usize + 1]; let n = GetWindowTextW(self.hwnd(), &mut b); String::from_utf16_lossy(&b[..n as usize]).replace("\r\n", "\n") } }
    /// Changes the text without calling `on_change`.
    pub fn set(&self, s: &str) { let s = if self.many { s.replace("\r\n", "\n").replace('\n', "\r\n") } else { s.to_string() }; self.quiet.set(true); self.hold(|| { let _ = unsafe { SetWindowTextW(self.hwnd(), &HSTRING::from(s)) }; }); self.quiet.set(false) }
    /// Makes several changes appear as one. Windows would otherwise draw each step, which looks like blinking.
    pub fn hold<T>(&self, f: impl FnOnce() -> T) -> T { unsafe {
        let h = self.hwnd(); let first = self.held.get() == 0 && self.shown.get(); if first { SendMessageW(h, WM_SETREDRAW, Some(WPARAM(0)), None); } let n = self.held.get(); self.held.set(n + if first || n > 0 { 1 } else { 0 }); let r = f(); self.held.set(n);
        if first { if self.shown.get() { SendMessageW(h, WM_SETREDRAW, Some(WPARAM(1)), None); let _ = InvalidateRect(Some(h), None, false); let _ = UpdateWindow(h); } self.sync_caret() } r
    } }
    /// Chrome shows no cursor while something is selected, so a finished address doesn't end in a stray bar.
    fn sync_caret(&self) { if !self.focused() { return } let (a, b) = self.selection(); let off = a != b; if self.caret_off.replace(off) != off { let _ = unsafe { if off { HideCaret(Some(self.hwnd())) } else { ShowCaret(Some(self.hwnd())) } }; } }
    /// Changes the text as if someone had typed it.
    pub fn enter(&self, s: &str) { self.set(s); self.caret_to_end(); let f = self.on_change.borrow().clone(); if let Some(f) = f { f() } }
    fn send(&self, m: u32, w: usize, l: isize) -> isize { unsafe { SendMessageW(self.hwnd(), m, Some(WPARAM(w)), Some(LPARAM(l))).0 } }
    pub fn select(&self, from: usize, to: usize) { self.send(EM_SETSEL, from, to as isize); }
    pub fn select_all(&self) { self.send(EM_SETSEL, 0, -1); }
    pub fn caret_to_end(&self) { let n = unsafe { GetWindowTextLengthW(self.hwnd()) } as usize; self.select(n, n) }
    /// Start and end of the selection, counted the way Windows counts.
    pub fn selection(&self) -> (usize, usize) { let (mut a, mut b) = (0u32, 0u32); self.send(EM_GETSEL, &raw mut a as usize, &raw mut b as isize); (a as usize, b as usize) }
    pub fn cut(&self) { self.send(WM_CUT, 0, 0); }
    pub fn copy(&self) { self.send(WM_COPY, 0, 0); }
    pub fn paste(&self) { self.send(WM_PASTE, 0, 0); }
    pub fn focused(&self) -> bool { unsafe { GetFocus() == self.hwnd() } }
    pub fn focus(&self) { self.show(true); let _ = unsafe { SetFocus(Some(self.hwnd())) }; }
    pub fn show(&self, on: bool) { self.shown.set(on); if self.held.get() > 0 { if !on { let _ = unsafe { ShowWindow(self.hwnd(), SW_HIDE) }; } return } unsafe { if IsWindowVisible(self.hwnd()).as_bool() != on || GetWindowLongW(self.hwnd(), GWL_STYLE) as u32 & WS_VISIBLE.0 != if on { WS_VISIBLE.0 } else { 0 } { let _ = ShowWindow(self.hwnd(), if on { SW_SHOWNA } else { SW_HIDE }); } } }
    /// How tall the text is, for boxes that grow.
    pub fn line_height(&self) -> f32 { (self.size * 1.34).ceil() }

    /// Puts the box in its place and in the current colours. Called while drawing, so it only does work when something changed.
    pub fn put(&self, r: Rect, scale: f32, text: Color, back: Color, hint: Color) { unsafe {
        let h = self.hwnd(); if self.scale.replace(scale) != scale { let f = gdi_font(self.size, scale); let old = self.font.replace(f); SendMessageW(h, WM_SETFONT, Some(WPARAM(f.0 as usize)), Some(LPARAM(1))); let _ = DeleteObject(old.into()); self.send(EM_SETMARGINS, (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize, 0); }
        let c = Some((text.colorref(), back.colorref(), hint.colorref())); if self.colours.replace(c) != c { let old = self.brush.replace(CreateSolidBrush(COLORREF(back.colorref()))); let _ = DeleteObject(old.into()); let _ = InvalidateRect(Some(h), None, true); }
        let high = if self.many { r.h } else { self.line_height().min(r.h) }; let y = r.y + ((r.h - high) / 2.0).floor(); let px = |v: f32| (v * scale).round() as i32; let s = (px(r.x), px(y), px(r.w), px(high)); if self.spot.replace(s) != s { let _ = SetWindowPos(h, None, s.0, s.1, s.2, s.3, SWP_NOZORDER | SWP_NOACTIVATE); }
    } }
}
impl Drop for Edit { fn drop(&mut self) { unsafe { let _ = EDITS.try_with(|m| m.borrow_mut().remove(&(self.hwnd().0 as isize))); if IsWindow(Some(self.hwnd())).as_bool() { let _ = DestroyWindow(self.hwnd()); } let _ = DeleteObject(self.font.get().into()); let _ = DeleteObject(self.brush.get().into()); } } }

/// Rubs out the word before the cursor.
fn erase_word(e: &Edit) { let (a, b) = e.selection(); if a == b { let t: Vec<u16> = e.text().encode_utf16().collect(); let mut i = a.min(t.len()); let blank = |c: u16| char::from_u32(c as u32).is_some_and(char::is_whitespace); while i > 0 && blank(t[i - 1]) { i -= 1 } while i > 0 && !blank(t[i - 1]) { i -= 1 } e.select(i, a) } let s = wide(""); e.send(EM_REPLACESEL, 1, s.as_ptr() as isize); }

extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT { crate::exec::guard(|| handle(h, m, w, l)).unwrap_or_default() }
fn handle(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { unsafe {
    let Some(e) = find(h) else { return DefSubclassProc(h, m, w, l) };
    match m {
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let f = e.on_key.borrow().clone(); if let Some(f) = f && f(w.0 as u16) { let mut m = MSG::default(); let _ = PeekMessageW(&mut m, Some(h), WM_CHAR, WM_CHAR, PM_REMOVE); return LRESULT(0) } // and swallow the character it would have typed
            if ctrl() && !alt() { if w.0 as u16 == b'A' as u16 { e.select_all(); return LRESULT(0) } if w.0 as u16 == VK_BACK.0 { erase_word(&e); return LRESULT(0) } }
        }
        WM_CHAR if matches!(w.0, 0x7F | 1) || !e.many && matches!(w.0, 13 | 27 | 9) => return LRESULT(0), // the characters behind Ctrl+Backspace, Ctrl+A, Enter, Esc and Tab, which would beep
        WM_LBUTTONDOWN if !e.focused() && !e.many => { super::popup::pressed_in(h); e.focus(); e.select_all(); return LRESULT(0) }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => super::popup::pressed_in(h),
        WM_CONTEXTMENU => { let f = e.on_menu.borrow().clone(); if let Some(f) = f { f(); return LRESULT(0) } }
        WM_SETFOCUS | WM_KILLFOCUS => { let r = DefSubclassProc(h, m, w, l); e.caret_off.set(false); let f = e.on_focus.borrow().clone(); if let Some(f) = f { f(m == WM_SETFOCUS) } e.sync_caret(); return r }
        WM_ERASEBKGND => return LRESULT(1), // WM_PAINT covers all of it
        WM_PAINT => { // drawn out of sight first, then put on screen in one go
            let mut ps = PAINTSTRUCT::default(); let dc = BeginPaint(h, &mut ps); let mut b = RECT::default(); let _ = GetClientRect(h, &mut b); let mem = CreateCompatibleDC(Some(dc)); let (wide_, high) = (b.right.max(1), b.bottom.max(1)); let mut bits = std::ptr::null_mut(); let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: wide_, biHeight: -high, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() }; let bmp = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap_or_default(); let was = SelectObject(mem, bmp.into()); FillRect(mem, &b, e.brush.get()); let old = SelectObject(mem, e.font.get().into());
            DefSubclassProc(h, WM_PRINTCLIENT, WPARAM(mem.0 as usize), LPARAM(PRF_CLIENT as isize)); if GetWindowTextLengthW(h) == 0 && !e.hint.borrow().is_empty() && let Some((_, _, c)) = e.colours.get() { SelectObject(mem, e.font.get().into()); SetTextColor(mem, COLORREF(c)); SetBkMode(mem, TRANSPARENT); let mut t = wide(&e.hint.borrow()); t.pop(); let mut r = b; DrawTextW(mem, &mut t, &mut r, DT_LEFT | DT_TOP | DT_END_ELLIPSIS | DT_SINGLELINE | DT_NOPREFIX); }
            if !bits.is_null() && let Some((text, back, _)) = e.colours.get() { let (from, to) = e.selection(); if from != to { let _ = GdiFlush(); soften(std::slice::from_raw_parts_mut(bits.cast(), (wide_ * high) as usize), wide_ as usize, text, back) } }
            let _ = BitBlt(dc, 0, 0, b.right, b.bottom, Some(mem), 0, 0, SRCCOPY); SelectObject(mem, old); SelectObject(mem, was); let _ = DeleteObject(bmp.into()); let _ = DeleteDC(mem); let _ = EndPaint(h, &ps); return LRESULT(0)
        }
        _ => {}
    }
    match m {
        WM_CHAR | WM_PASTE | WM_CUT | WM_CLEAR | WM_UNDO | EM_REPLACESEL | EM_SETSEL | EM_UNDO => e.hold(|| DefSubclassProc(h, m, w, l)),
        WM_KEYDOWN | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_MOUSEMOVE => { let r = DefSubclassProc(h, m, w, l); e.sync_caret(); r }
        _ => DefSubclassProc(h, m, w, l),
    }
} }

/// A box with its own background, as used in panels.
pub fn boxed(ui: &mut Ui, e: &Rc<Edit>, id: &str, name: &str, r: Rect) {
    ui.pen.fill(r, 8.0, ui.p.field); if e.focused() { ui.pen.outline(r, 8.0, 1.5, ui.p.accent) } let inside = Rect::new(r.x + 10.0, r.y + 3.0, r.w - 20.0, r.h - 6.0); e.put(inside, ui.scale, ui.p.text, ui.p.field, ui.p.text2); e.show(true); let _ = PCWSTR::null();
    let b = e.clone(); ui.add(El { id: id.into(), rect: r, role: Role::Edit, name: name.into(), focusable: true, edit: Some(e.clone()), text_cursor: true, press: Some(Rc::new(move |_| b.focus())), ..Default::default() })
}

pub fn clipboard() -> String { unsafe {
    use windows::Win32::System::{DataExchange::*, Memory::*, Ole::CF_UNICODETEXT}; if OpenClipboard(None).is_err() { return String::new() }
    let s = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().map(|d| { let g = HGLOBAL(d.0); let p = GlobalLock(g) as *const u16; if p.is_null() { return String::new() } let max = GlobalSize(g) / 2; let n = (0..max).find(|i| *p.add(*i) == 0).unwrap_or(max); let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n)); let _ = GlobalUnlock(g); s }).unwrap_or_default(); let _ = CloseClipboard(); s
} }
/// Starzline Files uses this. The browser itself never writes to the clipboard.
#[allow(dead_code)]
pub fn copy(s: &str) { unsafe {
    use windows::Win32::System::{DataExchange::*, Memory::*, Ole::CF_UNICODETEXT}; let t = wide(s); if OpenClipboard(None).is_err() { return } let _ = EmptyClipboard();
    if let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, t.len() * 2) { let p = GlobalLock(g) as *mut u16; if !p.is_null() { std::ptr::copy_nonoverlapping(t.as_ptr(), p, t.len()); let _ = GlobalUnlock(g); let _ = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(g.0))); } } let _ = CloseClipboard();
} }

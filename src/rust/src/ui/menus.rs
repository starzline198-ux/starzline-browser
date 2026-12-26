//! Menus.
use super::gfx::{Rect, font, measure};
use super::popup::{Kind, Place, Popup};
use super::surface::{Act, El, Role, Ui};
use crate::core::favicons::Picture;
use crate::exec;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

/// Draws a row of its own and says how wide it needs to be.
pub type Custom = Rc<dyn Fn(&mut Ui, Rect)>;
#[derive(Clone, Default)]
pub struct Item { pub text: String, pub icon: &'static str, pub pic: Option<Rc<Picture>>, pub keys: String, pub off: bool, pub run: Option<Act>, pub sub: Vec<Item>, pub line: bool, pub custom: Option<Custom> }
pub fn item(icon: &'static str, text: impl Into<String>, keys: &str, f: impl Fn() + 'static) -> Item { Item { text: text.into(), icon, keys: pretty(keys), run: Some(Rc::new(f)), ..Default::default() } }
pub fn line() -> Item { Item { line: true, ..Default::default() } }
impl Item { pub fn off_if(self, off: bool) -> Self { Self { off, ..self } } }
pub fn pretty(k: &str) -> String { k.replace("Escape", "Esc").replace("PageDown", "PgDn").replace("PageUp", "PgUp").replace("Delete", "Del").replace("OemPlus", "Plus").replace("OemMinus", "Minus") }

const ROW: f32 = 32.0; const GAP: f32 = 9.0; const PAD: f32 = 5.0;
struct Menu { items: Vec<Item>, at: Cell<Option<usize>>, scroll: Cell<f32>, sub: RefCell<Option<(usize, Rc<Popup>)>>, over: Cell<Option<usize>> }
impl Menu {
    fn height(&self) -> f32 { self.items.iter().map(|i| if i.line { GAP } else { ROW }).sum::<f32>() + 2.0 * PAD }
    fn top(&self, n: usize) -> f32 { PAD + self.items[..n].iter().map(|i| if i.line { GAP } else { ROW }).sum::<f32>() }
    fn step(&self, back: bool) { let n = self.items.len() as isize; let mut i = self.at.get().map_or(if back { 0 } else { -1 }, |i| i as isize); for _ in 0..n { i = (i + if back { -1 } else { 1 }).rem_euclid(n); let x = &self.items[i as usize]; if !x.line && !x.off && x.custom.is_none() { self.at.set(Some(i as usize)); return } } }
}

pub fn at_mouse(owner: HWND, private: bool, items: Vec<Item>) -> Option<Rc<Popup>> { let mut p = POINT::default(); let _ = unsafe { GetCursorPos(&mut p) }; show(owner, private, Place::Left, RECT { left: p.x, top: p.y, right: p.x, bottom: p.y - 4 }, (owner, "menu"), items) }

/// `from` is the window and control it opens from. Everything opened along the way closes when something is chosen.
pub fn show(owner: HWND, private: bool, place: Place, anchor: RECT, from: (HWND, &str), items: Vec<Item>) -> Option<Rc<Popup>> {
    let m = Rc::new(Menu { items, at: Cell::new(None), scroll: Cell::new(0.0), sub: Default::default(), over: Cell::new(None) }); let me: Rc<RefCell<Option<std::rc::Weak<Popup>>>> = Default::default();
    let (d, own) = (m.clone(), me.clone()); let root = if place == Place::Side { None } else { Some(()) }; let _ = root;
    let popup = Popup::open(owner, private, Kind::Menu, place, anchor, from, move |ui| {
        let m = &d; let words = m.items.iter().filter(|i| !i.line).map(|i| measure(&i.text, font(13.0)).0.min(320.0) + if i.keys.is_empty() { 0.0 } else { measure(&i.keys, font(12.0)).0 + 28.0 } + if i.sub.is_empty() { 0.0 } else { 24.0 }).fold(0.0, f32::max); let icons = m.items.iter().any(|i| !i.icon.is_empty() || i.pic.is_some());
        let left = if icons { 40.0 } else { 14.0 }; let custom = if m.items.iter().any(|i| i.custom.is_some()) { 262.0 } else { 0.0 }; let w = (words + left + 18.0).max(custom).max(150.0) + 2.0 * PAD; ui.want(w, m.height()); m.scroll.set(m.scroll.get().clamp(0.0, (m.height() - ui.h).max(0.0)));
        // resting on an entry with more behind it opens that; moving to another closes it
        let hot = (0..m.items.len()).find(|i| ui.is_hot(&format!("i{i}"))); if hot != m.over.get() { m.over.set(hot); if let Some(h) = hot { m.at.set(Some(h)); let (m, own) = (m.clone(), own.clone()); exec::after(160, move || if m.over.get() == Some(h) && let Some(p) = own.borrow().as_ref().and_then(std::rc::Weak::upgrade) { branch(&m, &p, h, owner, private) }); } }
        let mut y = PAD - m.scroll.get();
        for (n, i) in m.items.iter().enumerate() {
            if i.line { let c = ui.p.line; ui.pen.fill(Rect::new(10.0, y + 4.0, ui.w - 20.0, 1.0), 0.0, c); y += GAP; continue }
            let r = Rect::new(PAD, y, ui.w - 2.0 * PAD, ROW); y += ROW; let icon = Rect::new(r.x + 10.0, r.y, 16.0, ROW); let k = if i.off { 0.4 } else { 1.0 };
            if let Some(f) = &i.custom { ui.pen.icon(i.icon, icon, 15.0, ui.p.text2); f(ui, Rect::new(r.x + left, r.y, r.w - left, ROW)); continue }
            if m.at.get() == Some(n) && !i.off { ui.pen.fill(r, 6.0, ui.p.hover) } if let Some(p) = &i.pic { ui.site_icon(p, icon.center(16.0, 16.0), 1.0) } else if !i.icon.is_empty() { ui.pen.icon(i.icon, icon, 15.0, ui.p.text2.fade(k)) }
            let c = ui.p.text.fade(k); ui.line(&i.text, Rect::new(r.x + left, r.y, (r.w - left - 14.0).min(320.0), ROW), font(13.0), c); if !i.keys.is_empty() { let kw = measure(&i.keys, font(12.0)).0; let c = ui.p.text2.fade(k); ui.line(&i.keys, Rect::new(r.right() - 13.0 - kw, r.y, kw + 2.0, ROW), font(12.0), c); }
            if !i.sub.is_empty() { ui.pen.icon("chevron-right", Rect::new(r.right() - 24.0, r.y, 14.0, ROW), 13.0, ui.p.text2.fade(k)) }
            let (m2, own) = (m.clone(), own.clone()); ui.add(El { id: format!("i{n}"), rect: r, role: Role::Item, name: i.text.clone(), off: i.off, opens: !i.sub.is_empty(), click: Some(Rc::new(move || if let Some(p) = own.borrow().as_ref().and_then(std::rc::Weak::upgrade) { choose(&m2, &p, n, owner, private) })), ..Default::default() });
        }
    })?;
    *me.borrow_mut() = Some(Rc::downgrade(&popup)); let (k, p) = (m.clone(), Rc::downgrade(&popup));
    *popup.keys.borrow_mut() = Some(Rc::new(move |key| {
        let Some(p) = p.upgrade() else { return false };
        match VIRTUAL_KEY(key) { VK_DOWN => k.step(false), VK_UP => k.step(true), VK_RETURN | VK_SPACE => if let Some(n) = k.at.get() { choose(&k, &p, n, owner, private) }, VK_RIGHT => if let Some(n) = k.at.get() { branch(&k, &p, n, owner, private) }, VK_LEFT if place == Place::Side => { p.close(); return true } _ => return false }
        if let Some(n) = k.at.get() { let (y, h) = (k.top(n), p.surface.size().1); if y < k.scroll.get() { k.scroll.set(y - PAD) } else if y + ROW > k.scroll.get() + h { k.scroll.set(y + ROW + PAD - h) } } p.redraw(); true
    }));
    let (k, p) = (m, Rc::downgrade(&popup)); *popup.surface.wheel.borrow_mut() = Some(Rc::new(move |_, d| { k.scroll.set(k.scroll.get() - d * 64.0); if let Some(p) = p.upgrade() { p.redraw() } })); popup.show(); Some(popup)
}
fn branch(m: &Rc<Menu>, p: &Rc<Popup>, n: usize, owner: HWND, private: bool) {
    let open = m.sub.borrow().as_ref().filter(|s| s.1.is_open()).map(|s| (s.0, s.1.clone())); if let Some((i, s)) = open { if i == n { return } s.close() } let i = &m.items[n]; if i.sub.is_empty() || i.off || !p.is_open() { return }
    let Some(e) = p.surface.el(&format!("i{n}")) else { return }; let s = show(owner, private, Place::Side, p.surface.to_screen(e.rect), (p.surface.hwnd(), "sub"), i.sub.clone()); *m.sub.borrow_mut() = s.map(|s| (n, s))
}
fn choose(m: &Rc<Menu>, p: &Rc<Popup>, n: usize, owner: HWND, private: bool) { let i = &m.items[n]; if i.off { return } if !i.sub.is_empty() { return branch(m, p, n, owner, private) } super::popup::close_menus(); if let Some(f) = i.run.clone() { exec::post(move || f()) } }

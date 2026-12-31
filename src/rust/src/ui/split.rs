//! Two tabs side by side. One of them has the keyboard: the address bar, the menus and anything a site asks for are about that one.
//! Each half says which site it is, because the address bar can only say it for one of them.
use super::gfx::{Rect, font};
use super::surface::{El, Ui, act};
use super::{popup, window::Window};
use crate::core::session::{self, SavedSplit};
use crate::core::omnibox;
use crate::engine::tab::{State, Tab};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The line above each page, and the gap between the pages.
const HEAD: f32 = 30.0; const GAP: f32 = 6.0; const LEAST: f32 = 190.0;

/// Two tabs that are shown together. While tabs are being brought back it may have only one of them, and then it does nothing.
pub struct Split { pub id: String, pub left: RefCell<Weak<Tab>>, pub right: RefCell<Weak<Tab>>, /** How much of the width the left one has. */ pub share: Cell<f32> }
impl Split {
    fn new(id: String, share: f32) -> Rc<Self> { Rc::new(Self { id, left: Default::default(), right: Default::default(), share: Cell::new(if share.is_finite() { share.clamp(0.1, 0.9) } else { 0.5 }) }) }
    fn side(&self, right: bool) -> &RefCell<Weak<Tab>> { if right { &self.right } else { &self.left } }
    pub fn is_right(&self, t: &Tab) -> bool { self.right.borrow().upgrade().is_some_and(|r| r.id == t.id) }
}
/// What is drawn below the toolbar, apart from the pages.
#[derive(Clone, Copy, PartialEq)]
pub enum Area { Side, Heads, Gap }

impl Window {
    /// The tab in front, and the one beside it if there is one.
    pub fn shown(&self) -> Vec<Rc<Tab>> { let Some(t) = self.active() else { return vec![] }; let mate = if self.full_by_page() { None } else { t.mate() }; std::iter::once(t).chain(mate).collect() }
    /// The width left for the pages, shared out.
    fn halves(&self, s: &Split) -> (Rect, Rect) {
        let r = self.page(); let room = (r.w - GAP).max(2.0); let least = LEAST.min(room * 0.4); let a = (room * s.share.get()).clamp(least, room - least).round(); (Rect::new(r.x, r.y, a, r.h), Rect::new(r.x + a + GAP, r.y, room - a, r.h))
    }
    /// Where a tab's page goes.
    pub fn place_of(&self, t: &Tab) -> Rect {
        let Some(s) = t.split.borrow().clone().filter(|_| t.mate().is_some() && !self.full_by_page()) else { return self.page() }; let (a, b) = self.halves(&s); let r = if s.is_right(t) { b } else { a }; Rect::new(r.x, r.y + HEAD, r.w, (r.h - HEAD).max(1.0))
    }
    pub fn areas(&self) -> Vec<(Area, Rect)> {
        let mut l: Vec<_> = self.side().map(|r| (Area::Side, r)).into_iter().collect(); let r = self.page();
        if let Some(t) = self.active() && t.mate().is_some() && !self.full_by_page() && let Some(s) = t.split.borrow().clone() { let (a, _) = self.halves(&s); l.push((Area::Heads, Rect { h: HEAD, ..r })); l.push((Area::Gap, Rect::new(a.right(), r.y + HEAD, GAP, (r.h - HEAD).max(1.0)))) } l
    }

    /// Shows two tabs side by side, `a` on the left. One of them should be the tab in front.
    pub fn split(self: &Rc<Self>, a: &Rc<Tab>, b: &Rc<Tab>) {
        if a.id == b.id { return } for t in [a, b] { self.unsplit(t) } let s = Split::new(crate::core::new_id(), 0.5); *s.left.borrow_mut() = Rc::downgrade(a); *s.right.borrow_mut() = Rc::downgrade(b); for t in [a, b] { *t.split.borrow_mut() = Some(s.clone()) }
        self.put(b, self.index(a) + 1); self.beside_front(); self.layout(); session::changed()
    }
    /// The one beside the tab in front has to be there too, awake and in its place.
    pub fn beside_front(self: &Rc<Self>) {
        let Some(m) = self.active().and_then(|t| t.mate()).filter(|_| !self.full_by_page()) else { return }; self.place_web_view(&m);
        if m.awake() { m.show() } else if m.state.get() != State::Crashed && !m.address().is_empty() { m.last_active.set(std::time::Instant::now()); self.load(&m) }
    }
    /// Stops showing a tab together with another. Both stay open.
    pub fn unsplit(self: &Rc<Self>, t: &Rc<Tab>) {
        let m = t.mate(); t.split.take(); let Some(m) = m else { return }; m.split.take(); let front = self.active().map(|t| t.id); for x in [t, &m] { if front == Some(if x.id == t.id { m.id } else { t.id }) { x.hide() } } self.layout(); session::changed()
    }
    /// The Split view command: ends it, or starts one with a new tab.
    pub fn toggle_split(self: &Rc<Self>) {
        let Some(t) = self.active() else { return }; if t.mate().is_some() { return self.unsplit(&t) } let g = t.group.borrow().clone(); let n = self.open_at("starzline://newtab/", self.index(&t) + 1, g.as_ref()); self.split(&t, &n); self.address.focus_all()
    }
    pub fn swap_split(self: &Rc<Self>, t: &Tab) { if let Some(s) = &*t.split.borrow() { s.left.swap(&s.right); s.share.set(1.0 - s.share.get()) } self.layout(); session::changed() }
    /// Puts back a tab that was in a split view, which starts again once both are there.
    pub fn split_again(self: &Rc<Self>, t: &Rc<Tab>, s: &SavedSplit) {
        let l = self.tabs.borrow().clone(); let old = l.iter().filter(|x| x.id != t.id).find_map(|x| x.split.borrow().clone().filter(|p| p.id == s.id && p.side(s.right).borrow().upgrade().is_none())); let p = old.unwrap_or_else(|| Split::new(s.id.clone(), s.share as f32));
        *p.side(s.right).borrow_mut() = Rc::downgrade(t); *t.split.borrow_mut() = Some(p); if t.is_shown() && t.mate().is_some() { self.beside_front(); self.layout() }
    }

    /// The gap between the pages is being dragged.
    pub fn drag_gap(&self, x: f32) { let Some(s) = self.active().and_then(|t| t.split.borrow().clone()) else { return }; let r = self.page(); let room = (r.w - GAP).max(2.0); let least = (LEAST / room).min(0.4); s.share.set(((x - r.x - GAP / 2.0) / room).clamp(least, 1.0 - least)); self.layout() }
    pub fn draw_gap(self: &Rc<Self>, ui: &mut Ui, r: Rect) {
        let k = ui.lit("gap", true); ui.pen.fill(r, 0.0, ui.p.surface.mix(ui.p.accent, 0.8 * k)); ui.pen.fill(Rect::new(r.x + 2.0, r.y + r.h / 2.0 - 18.0, 2.0, 36.0), 1.0, ui.p.text2.fade(0.55)); let (a, b) = (self.clone(), self.clone());
        ui.add(El { id: "gap".into(), rect: r, name: "Drag to give one page more room".into(), sideways: true, press: Some(Rc::new(move |_| a.dragging_gap.set(true))), double: Some(Rc::new(move || { if let Some(s) = b.active().and_then(|t| t.split.borrow().clone()) { s.share.set(0.5) } b.layout(); session::changed() })), ..Default::default() })
    }
    pub fn draw_heads(self: &Rc<Self>, ui: &mut Ui, r: Rect) {
        ui.pen.fill(r, 0.0, ui.p.surface); let Some(t) = self.active() else { return }; let Some(s) = t.split.borrow().clone() else { return }; let (a, b) = self.halves(&s); let (Some(x), Some(y)) = (s.left.borrow().upgrade(), s.right.borrow().upgrade()) else { return };
        for (n, (h, q)) in [(&x, a), (&y, b)].into_iter().enumerate() { self.draw_head(ui, h, Rect { h: HEAD, ..q }, h.id == t.id, n == 1) }
    }
    fn draw_head(self: &Rc<Self>, ui: &mut Ui, t: &Rc<Tab>, r: Rect, on: bool, right: bool) {
        let p = ui.p; let side = if right { "right" } else { "left" }; let id = format!("half{side}"); let k = ui.lit(&id, !on); let b = Rect::new(r.x + 4.0, r.y + 1.0, r.w - 8.0, r.h - 5.0); if on { ui.pen.fill(b, 8.0, p.field); ui.pen.fill(Rect::new(b.x + 8.0, r.bottom() - 2.5, b.w - 16.0, 2.0), 1.0, p.accent) } else if k > 0.0 { ui.pen.fill(b, 8.0, p.hover.fade(k)) }
        let u = t.address(); let (icon, warn) = super::address::safety(t); let c = if warn { p.danger } else if t.is_internal() { p.accent_text } else { p.text2 }; let ir = Rect::new(b.x + 6.0, b.y, 18.0, b.h); if icon == "mark" { ui.pen.solid(icon, ir, 13.0, c) } else { ui.pen.icon(icon, ir, 13.0, c) }
        let mut x = ir.right() + 5.0; let end = b.right() - 30.0; let f = font(12.0); if warn { x += ui.line("Not secure", Rect::new(x, b.y, (end - x).max(1.0), b.h), f, c) + 8.0 }
        let asks = !on && !t.prompts.borrow().is_empty(); let word = "Wants to ask you something"; let end = if asks { let w = super::gfx::measure(word, f).0 + 18.0; let q = Rect::new((end - w).max(x), b.y + 2.0, w.min(end - x), b.h - 4.0); ui.pen.fill(q, 7.0, p.accent); ui.line(word, Rect::new(q.x + 9.0, q.y, q.w - 12.0, q.h), f, p.on_accent); q.x - 6.0 } else { end };
        let host = omnibox::host_of(&u); let site = if omnibox::is_web_url(&u) { super::address::fit(&host, f, end - x) } else { t.display_title() }; ui.line(&site, Rect::new(x, b.y, (end - x).max(1.0), b.h), f, if on { p.text } else { p.text2 });
        let what = if omnibox::is_web_url(&u) { host } else { t.display_title() }; let (w, t1) = (self.clone(), t.clone()); let say = format!("{what}, {side} page{}{}", if warn { ", not secure" } else { "" }, if asks { ", wants to ask you something" } else { "" }); ui.add(El { rect: b, focusable: true, selected: on, tip: if on { String::new() } else { t.display_title() }, ..act(id, say, move || { popup::close_all(); w.activate(&t1); w.focus_page() }) });
        let (w, t1) = (self.clone(), t.clone()); ui.icon_button(Rect::new(b.right() - 26.0, b.y + 1.0, 24.0, b.h - 2.0), "x", 13.0, p.text, El { tip: "Stop showing this page here\nIts tab stays open.".into(), ..act(format!("unsplit{side}"), format!("Stop showing the {side} page"), move || { if t1.is_active() && let Some(m) = t1.mate() { w.activate(&m) } w.unsplit(&t1); w.focus_page() }) })
    }
}

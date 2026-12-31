//! The row of tabs.
use super::gfx::{Rect, font, measure};
use super::surface::{El, Role, Ui, act};
use super::window::Window;
use super::{groups::title, menus, theme};
use crate::core::{groups::Group, omnibox, session, settings, shell};
use crate::engine::tab::{State, Tab};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;
use url::Url;

const MIN: f32 = 78.0; const MAX: f32 = 228.0; const PINNED: f32 = 42.0; const GAP: f32 = 3.0;
/// `y` is where in the row it was taken hold of. `far` is whether it has been outside its window.
struct Drag { id: u32, grab: f32, start: f32, x: f32, y: f32, /** The same for tabs down the side: how far down the tab it was taken hold of, and where the tab is now. */ down: f32, top: f32, moved: bool, far: bool }
/// How far above or below the row a tab has to go to come loose.
const TEAR: f32 = 22.0;
/// One thing in the row: the name of a group, with how many tabs it has, or a tab. Tabs in folded groups aren't in it.
enum Bit { Name(Rc<Group>, usize), Tab(Rc<Tab>) }
impl Bit { /** Whether a control is this one, or a button on it. */ fn owns(&self, id: &str) -> bool { match self { Bit::Name(g, _) => id.strip_prefix('g') == Some(g.id.as_str()), Bit::Tab(t) => ["tab", "close", "sound"].iter().any(|k| id.strip_prefix(k).is_some_and(|n| n == t.id.to_string())) } } }
fn bits(w: &Window) -> Vec<Bit> {
    let l = w.tabs.borrow(); let mut out = vec![]; let mut last: Option<Rc<Group>> = None;
    for t in l.iter() { let g = t.group.borrow().clone(); if let Some(g) = &g && !last.as_ref().is_some_and(|x| Rc::ptr_eq(x, g)) { out.push(Bit::Name(g.clone(), l.iter().filter(|x| x.is_in(g)).count())) } if g.as_ref().is_none_or(|g| !g.folded.get()) { out.push(Bit::Tab(t.clone())) } last = g } out
}
/// What's written on a group's name, and how wide that makes it.
fn label(g: &Group, n: usize) -> (String, f32) { let name = g.name.borrow().trim().to_string(); let s = match (name.is_empty(), g.folded.get()) { (true, false) => return (name, 22.0), (true, true) => n.to_string(), (false, false) => name, (false, true) => format!("{name}  {n}") }; let wide = measure(&s, font(12.0).bold()).0.min(150.0); (s, wide + 18.0) }
/// Down the side: how tall things are, and the room above the tabs for the buttons.
const TALL: f32 = 34.0; const NAME: f32 = 28.0; const HEAD: f32 = 44.0; const STEP: f32 = 2.0;
/// Where the first tab starts.
const LEFT: f32 = 8.0;
#[derive(Default)]
pub struct Strip { before: Cell<(usize, f32)>, held: Cell<f32>, scroll: Cell<f32>, drag: RefCell<Option<Drag>>, at: Cell<Rect>, reveal: Cell<Option<u32>>, born: Cell<Option<Instant>>, /** A group was just folded or unfolded. */ folding: Cell<bool>, /** Drawn down the side last time. */ side: Cell<bool> }

impl Strip {
    /// Width of an ordinary tab in the room there is.
    fn tab_width(&self, l: &[Bit], room: f32) -> f32 { let (mut used, mut n) = (0.0, 0); for b in l { match b { Bit::Name(g, k) => used += label(g, *k).1 + GAP, Bit::Tab(t) if t.pinned.get() => used += PINNED + GAP, _ => n += 1 } } if n == 0 { return MAX } ((room - used) / n as f32 - GAP).clamp(MIN, MAX) }
    /// Where each thing starts, and how wide it is.
    fn spots(l: &[Bit], width: f32) -> Vec<(f32, f32)> { let mut x = 0.0; l.iter().map(|b| { let bw = match b { Bit::Name(g, n) => label(g, *n).1, Bit::Tab(t) if t.pinned.get() => PINNED, _ => width }; let s = (x, bw); x += bw + GAP; s }).collect() }
    pub fn folding(&self) { self.folding.set(true) }
    /// Closing several in a row shouldn't move the next close button out from under the pointer.
    pub fn hold(&self, w: &Window) { self.held.set(self.tab_width(&bits(w), self.at.get().w)) }
    pub fn reveal(&self, t: &Tab) { self.reveal.set(Some(t.id)); self.born.set(Some(Instant::now())) }
    pub fn wheel(&self, y: f32, by: f32, w: &Window) { let r = self.at.get(); if y >= r.y && y < r.bottom() { self.scroll.set(self.scroll.get() - by * 90.0); w.redraw() } }

    /// Whether holding something over this control does something: any tab, or a folded group.
    pub fn opens(&self, w: &Window, id: &str) -> bool { bits(w).iter().any(|b| b.owns(id) && match b { Bit::Tab(_) => true, Bit::Name(g, _) => g.folded.get() }) }
    /// Something dragged from a page or another program was held over it.
    pub fn open(&self, w: &Rc<Window>, id: &str) { match bits(w).into_iter().find(|b| b.owns(id)) { Some(Bit::Tab(t)) => w.activate(&t), Some(Bit::Name(g, _)) if g.folded.get() => w.fold(&g), _ => {} } }
    /// Something being dragged is near an end of the row, so more of it comes into view when there is more.
    pub fn nudge(&self, x: f32, y: f32, w: &Window) {
        let r = self.at.get(); if !r.inset(-8.0).has(x, y) { return } let (a, from, to) = if self.side.get() { (y, r.y, r.bottom()) } else { (x, r.x, r.right()) }; let by = if a < from + 20.0 { 0.12 } else if a > to - 20.0 { -0.12 } else { return }; self.wheel(r.y, by, w)
    }

    /// Draws the tabs in the room given and says where the last one ends.
    pub fn draw(&self, ui: &mut Ui, w: &Rc<Window>, r: Rect) -> f32 {
        if self.side.replace(false) { self.scroll.set(0.0) } self.at.set(r); let all = bits(w); let tabs: Vec<Rc<Tab>> = all.iter().filter_map(|b| if let Bit::Tab(t) = b { Some(t.clone()) } else { None }).collect(); let inside = ui.is_hot("strip") || all.iter().any(|b| b.owns(ui.hot())); if self.held.get() > 0.0 && !inside { self.held.set(0.0) }
        let width = self.tab_width(&all, r.w); let width = if self.held.get() > 0.0 { width.min(self.held.get()) } else { width };
        let spots = Self::spots(&all, width); let content = spots.last().map_or(0.0, |s| s.0 + s.1); let mut scroll = self.scroll.get();
        if let Some(i) = self.reveal.take().and_then(|id| all.iter().position(|b| matches!(b, Bit::Tab(t) if t.id == id))) { let (sx, sw) = spots[i]; if sx < scroll { scroll = sx } else if sx + sw > scroll + r.w { scroll = sx + sw - r.w } } scroll = scroll.clamp(0.0, (content - r.w).max(0.0)); self.scroll.set(scroll);
        let end = r.x + content.min(r.w); let active = w.active().map(|t| t.id); ui.add(El { id: "strip".into(), rect: r, role: Role::Tabs, name: "Tabs".into(), ..Default::default() });
        ui.forget(|k| k.strip_prefix("gx").is_none_or(|id| all.iter().any(|b| matches!(b, Bit::Name(g, _) if g.id == id))) && k.strip_prefix("tx").or_else(|| k.strip_prefix("tw")).or_else(|| k.strip_prefix("th")).or_else(|| k.strip_prefix("tf")).is_none_or(|id| tabs.iter().any(|t| id == t.id.to_string())));
        let drag = self.drag.borrow().as_ref().filter(|d| d.moved).map(|d| (d.id, d.x)); let mut places = vec![]; let mut names = vec![]; let mut lines: Vec<(Rc<Group>, f32, f32)> = vec![];
        // a new tab grows into place with the + button at its edge; a resized window, or many tabs at once, is simply there
        let now = (tabs.len(), r.w); let was = self.before.replace(now); let folding = self.folding.replace(false); let still = now.1 != was.1 || was.0 == 0 && !folding || now.0 > was.0 + 1 && !folding; const MS: f32 = 300.0;
        for (b, (sx, sw)) in all.iter().zip(&spots) {
            let to = r.x + sx - scroll; let t = match b { Bit::Tab(t) => t, Bit::Name(g, n) => { let key = format!("gx{}", g.id); let x = if still { ui.jump(&key, to); to } else { ui.glide(&key, to, MS) }; names.push((g.clone(), *n, Rect::new(x, r.y, *sw, r.h))); if !g.folded.get() { lines.push((g.clone(), x, x + sw)) } continue } };
            let wide = format!("tw{}", t.id); let tw = if still { ui.jump(&wide, *sw); *sw } else { ui.glide_from(&wide, 24f32.min(*sw), *sw, MS) }; let key = format!("tx{}", t.id);
            let tx = match drag { Some((id, dx)) if id == t.id => { ui.jump(&key, dx); dx } _ if still => { ui.jump(&key, to); to } _ => ui.glide_from(&key, to, to, MS) }; if let Some(l) = lines.last_mut().filter(|l| t.is_in(&l.0)) { (l.1, l.2) = (l.1.min(tx), l.2.max(tx + tw)) } places.push((t, Rect::new(tx, r.y, tw, r.h)));
        }
        let crowded = content > r.w + 0.5; if crowded { ui.clip(Rect::new(r.x - 8.0, r.y, r.w + 16.0, r.h)) }
        // a line under a group's tabs, from its name to its last one
        for (g, a, b) in &lines { ui.pen.fill(Rect::new(*a, r.bottom() - 3.5, b - a, 2.0), 1.0, theme::group_colour(g.colour.get(), ui.p.dark).0) }
        // the one in front is drawn last, over its neighbours
        let edge: f32 = if drag.is_some() { 0.0 } else { places.last().map_or(0.0, |x| x.1.right()) };
        places.sort_by_key(|(t, _)| (Some(t.id) == active) as u8 + 2 * (drag.is_some_and(|d| d.0 == t.id)) as u8); let from = ui.count(); for (g, n, b) in names { self.name(ui, w, &g, n, b, None) } for (t, b) in places { let full = if t.pinned.get() { PINNED } else { width }; self.tab(ui, w, t, b, Some(t.id) == active, b.w / full, false) }
        // but listed left to right, for screen readers
        ui.sort_from(from, |id| all.iter().position(|b| b.owns(id)));
        if crowded { ui.unclip() }
        if still { ui.jump("plus", end); end } else { ui.glide_from("plus", end, end, MS).max(edge.min(end)) } // the + button keeps to the last tab
    }

    /// Draws the tabs down the side, under a row of buttons. `slim` shows only their icons.
    pub fn draw_side(&self, ui: &mut Ui, w: &Rc<Window>, r: Rect, slim: bool) {
        if !self.side.replace(true) { self.scroll.set(0.0) } let r = Rect::new(r.x + 8.0, r.y + HEAD, r.w - 16.0, (r.h - HEAD - 8.0).max(1.0)); self.at.set(r); let all = bits(w); let spots = Self::rows(&all); let content = spots.last().map_or(0.0, |s| s.0 + s.1); let mut scroll = self.scroll.get();
        if let Some(i) = self.reveal.take().and_then(|id| all.iter().position(|b| matches!(b, Bit::Tab(t) if t.id == id))) { let (sy, sh) = spots[i]; if sy < scroll { scroll = sy } else if sy + sh > scroll + r.h { scroll = sy + sh - r.h } } scroll = scroll.clamp(0.0, (content - r.h).max(0.0)); self.scroll.set(scroll);
        let active = w.active().map(|t| t.id); ui.add(El { id: "strip".into(), rect: r, role: Role::Tabs, name: "Tabs".into(), ..Default::default() });
        ui.forget(|k| k.strip_prefix("gy").is_none_or(|id| all.iter().any(|b| matches!(b, Bit::Name(g, _) if g.id == id))) && k.strip_prefix("ty").or_else(|| k.strip_prefix("th")).or_else(|| k.strip_prefix("tf")).is_none_or(|id| all.iter().any(|b| matches!(b, Bit::Tab(t) if id == t.id.to_string()))));
        let drag = self.drag.borrow().as_ref().filter(|d| d.moved).map(|d| (d.id, d.top)); let now = (all.len(), r.h); let was = self.before.replace(now); let folding = self.folding.replace(false); let still = !folding && (now.1 != was.1 || was.0 == 0 || now.0 > was.0 + 2); const MS: f32 = 280.0; ui.clip(Rect::new(r.x - 8.0, r.y, r.w + 16.0, r.h));
        let mut held = None; let from = ui.count(); let mut lines: Vec<(Rc<Group>, f32, f32)> = vec![];
        for (b, (sy, sh)) in all.iter().zip(&spots) {
            let to = r.y + sy - scroll; let key = match b { Bit::Name(g, _) => format!("gy{}", g.id), Bit::Tab(t) => format!("ty{}", t.id) }; let y = match (b, drag) { (Bit::Tab(t), Some((id, dy))) if id == t.id => { ui.jump(&key, dy); dy } _ if still => { ui.jump(&key, to); to } _ => ui.glide(&key, to, MS) };
            match b { Bit::Name(g, n) => { if !g.folded.get() { lines.push((g.clone(), y + sh, y + sh)) } self.name(ui, w, g, *n, Rect::new(r.x, y, r.w, *sh), Some(slim)) }
                Bit::Tab(t) => { let grouped = t.group.borrow().is_some(); if let Some(l) = lines.last_mut().filter(|l| t.is_in(&l.0)) { l.2 = l.2.max(y + sh) } let b = if grouped { Rect::new(r.x + 8.0, y, r.w - 8.0, *sh) } else { Rect::new(r.x, y, r.w, *sh) }; if y + sh < r.y - 60.0 || y > r.bottom() + 60.0 { continue } if drag.is_some_and(|d| d.0 == t.id) { held = Some((t, b)) } else { self.tab(ui, w, t, b, Some(t.id) == active, 1.0, true) } } }
        }
        for (g, a, b) in &lines { ui.pen.fill(Rect::new(r.x + 1.0, *a, 2.0, (b - a).max(0.0)), 1.0, theme::group_colour(g.colour.get(), ui.p.dark).0) } if let Some((t, b)) = held { self.tab(ui, w, t, b, true, 1.0, true) } ui.unclip();
        ui.sort_from(from, |id| all.iter().position(|b| b.owns(id)))
    }
    /// Where each thing starts down the side, and how tall it is.
    fn rows(l: &[Bit]) -> Vec<(f32, f32)> { let mut y = 0.0; l.iter().map(|b| { let h = if let Bit::Name(..) = b { NAME } else { TALL }; let s = (y, h); y += h + STEP; s }).collect() }
    /// Where the first tab is in its window: the corner to hold a window by when it's dragged about by its only tab.
    fn corner(w: &Window) -> (f32, f32) { w.side().map_or((LEFT, 0.0), |s| (s.x + 8.0, s.y + HEAD)) }

    /// A group's name. A click hides or shows its tabs.
    fn name(&self, ui: &mut Ui, w: &Rc<Window>, g: &Rc<Group>, n: usize, r: Rect, side: Option<bool>) {
        let id = format!("g{}", g.id); let (ink, on) = theme::group_colour(g.colour.get(), ui.p.dark); let k = ui.lit(&id, true); let (s, wide) = label(g, n); let folded = g.folded.get();
        if let Some(slim) = side {
            let b = Rect::new(r.x, r.y + 3.0, r.w, r.h - 6.0); if slim { ui.pen.fill(Rect::new(r.x + 6.0, r.y + r.h / 2.0 - 3.0, r.w - 12.0, 6.0), 3.0, ink.fade(0.75 + 0.25 * k)) } else {
                let said = title(g, n); let wide = measure(&said, font(12.0).bold()).0.min(b.w - 50.0) + 18.0; ui.pen.fill(Rect { w: wide, ..b }, 7.0, ink); if k > 0.0 { ui.pen.fill(Rect { w: wide, ..b }, 7.0, ui.p.hover.fade(k)) } ui.line(&said, Rect::new(b.x + 9.0, b.y, wide - 16.0, b.h), font(12.0).bold(), on); let c = ui.p.text2; ui.pen.icon(if folded { "chevron-right" } else { "chevron-down" }, Rect::new(b.right() - 22.0, b.y, 16.0, b.h), 13.0, c); if folded { ui.line(&n.to_string(), Rect::new(b.x + wide + 7.0, b.y, 40.0, b.h), font(12.0), c); }
            }
        }
        else if s.is_empty() { ui.pen.dot(r.x + r.w / 2.0, r.y + r.h / 2.0, 6.0 + k, ink) } else { let b = Rect::new(r.x, r.y + (r.h - 22.0) / 2.0, r.w, 22.0); ui.pen.fill(b, 7.0, ink); if k > 0.0 { ui.pen.fill(b, 7.0, ui.p.hover.fade(k)) } ui.line(&s, Rect::new(b.x + 9.0, b.y, wide - 16.0, b.h), font(12.0).bold(), on); }
        let what = title(g, n); let (a, b) = ((w.clone(), g.clone()), (w.clone(), g.clone())); let say = format!("{what}, {}, {}", if n == 1 { "1 tab".into() } else { format!("{n} tabs") }, if folded { "folded" } else { "open" });
        ui.add(El { rect: r, hand: true, focusable: true, tip: format!("{what}\n{}", if folded { "Click to show its tabs. Right-click for more." } else { "Click to put its tabs away. Right-click for more." }), right: Some(Rc::new(move || b.0.show_group(&b.1))), ..act(id, say, move || a.0.fold(&a.1)) })
    }

    fn tab(&self, ui: &mut Ui, w: &Rc<Window>, t: &Rc<Tab>, r: Rect, on: bool, grown: f32, side: bool) {
        let attached = !side && settings::cur().tab_style == "attached"; let slim = side && r.w < 60.0; let (id, close, sound) = (format!("tab{}", t.id), format!("close{}", t.id), format!("sound{}", t.id)); let hot = ui.is_hot(&id) || ui.is_hot(&close) || ui.is_hot(&sound); let pinned = t.pinned.get(); let state = t.state.get(); let loading = t.loading.get();
        let asleep = state == State::Suspended && !loading && !on; let p = ui.p; let lift = ui.glide(&format!("th{}", t.id), if hot && !on { 1.0 } else { 0.0 }, if hot { 130.0 } else { 260.0 }); let title = t.display_title();
        if on && attached { let (l, t, e, b) = (r.x, r.y + 6.0, r.right(), r.bottom()); if r.w > 24.0 { ui.pen.path(&format!("M {} {b} A 8 8 0 0 0 {l} {} V {} A 10 10 0 0 1 {} {t} H {} A 10 10 0 0 1 {e} {} V {} A 8 8 0 0 0 {} {b} Z", l - 8.0, b - 8.0, t + 10.0, l + 10.0, e - 10.0, t + 10.0, b - 8.0, e + 8.0), p.surface, 0.0) } }
        else { let edge = if side { 0.0 } else { 5.0 }; let plate = Rect::new(r.x, r.y + edge, r.w, r.h - 2.0 * edge); let k = ui.glide(&format!("tf{}", t.id), if on { 1.0 } else { 0.0 }, 240.0); if k < 1.0 { ui.pen.fill(plate, 10.0, p.hover.fade((if side { lift } else { 0.5 + 0.5 * lift }) * (1.0 - k))) } if k > 0.6 { ui.pen.shadow(plate, 10.0) } if k > 0.0 { ui.pen.fill(plate, 10.0, p.surface.fade(k)) } }
        // the other half of what's on the screen
        if !on && t.is_shown() { let edge = if side { 0.0 } else { 5.0 }; ui.pen.outline(Rect::new(r.x, r.y + edge, r.w, r.h - 2.0 * edge), 10.0, 1.5, p.accent.fade(0.7)) }
        self.tab_element(ui, w, t, r, on, &id, &title);
        let y = r.y + if attached { 3.0 } else { 0.0 }; let mid = |x: f32, w: f32| Rect::new(x, y, w, r.h); let ix = r.x + if slim { (r.w - 16.0) / 2.0 } else if pinned && !side { 13.0 } else { 11.0 }; if r.w < 24.0 || grown < 0.4 { return } let ir = mid(ix, 16.0).center(16.0, 16.0);
        if loading { let a = t.last_active.get().elapsed().as_secs_f32() * 7.85; let (s, c) = a.sin_cos(); let (cx, cy, k) = (ir.x + 8.0, ir.y + 8.0, 6.5); if ui.can_move() { ui.again() } ui.pen.path(&format!("M {:.2} {:.2} A {k} {k} 0 0 1 {:.2} {:.2}", cx + s * k, cy - c * k, cx + c * k, cy + s * k), p.accent, 2.0) }
        else if let Some(i) = &*t.icon.borrow() { ui.site_icon(i, ir, if asleep { 0.5 } else { 1.0 }) }
        else { match own_icon(t) { "mark" => ui.pen.solid("mark", ir, 16.0, p.accent), i => ui.pen.icon(i, ir, 15.0, p.text2) } }
        if asleep { let (x, y) = (ir.right() - 0.5, ir.bottom() - 0.5); ui.pen.dot(x, y, 4.2, w.frame_colour()); ui.pen.dot(x, y, 2.8, p.text2) }
        if pinned && !side || slim { return } let closes = !pinned && if side { on || hot } else { on || r.w > 104.0 || hot && r.w > 60.0 }; let sounding = t.audible.get() || t.muted.get(); let room = r.w - 35.0 - if closes { 28.0 } else { 10.0 } - if sounding { 21.0 } else { 0.0 } - if side && pinned { 20.0 } else { 0.0 }; if side && pinned { ui.pen.icon("pin", mid(r.right() - 26.0, 16.0), 12.0, p.text2) }
        if room > 8.0 { ui.line(&title, mid(r.x + 35.0, room), font(12.5), p.text.fade(if asleep { 0.6 } else if on { 1.0 } else { 0.88 })); }
        if sounding { let m = t.muted.get(); let (a, b) = (w.clone(), t.clone()); ui.icon_button(mid(r.right() - if closes || side && pinned { 48.0 } else { 27.0 }, 20.0).center(20.0, 20.0), if m { "volume-x" } else { "volume-2" }, 13.0, p.text, act(sound, if m { "Unmute tab" } else { "Mute tab" }, move || a.toggle_mute(&b))) }
        if closes { let (a, b, c) = (w.clone(), t.clone(), (w.clone(), t.clone())); ui.icon_button(mid(r.right() - 27.0, 20.0).center(20.0, 20.0), "x", 13.0, p.text, El { middle: Some(Rc::new(move || c.0.close_tab(&c.1, true))), ..act(close, "Close tab", move || a.close_tab(&b, true)) }) }
    }

    fn tab_element(&self, ui: &mut Ui, w: &Rc<Window>, t: &Rc<Tab>, r: Rect, on: bool, id: &str, title: &str) {
        let (a, b, c, d) = ((w.clone(), t.clone()), (w.clone(), t.clone()), (w.clone(), t.clone()), (w.clone(), t.clone())); let (left, top) = (r.x, r.y);
        ui.add(El {
            id: id.into(), rect: r, role: Role::Tab, name: title.into(), status: match t.state.get() { State::Live => "Live", State::Frozen => "Frozen", State::Suspended => "Suspended", State::Crashed => "Crashed" }, selected: on, focusable: on, help: if t.mate().is_some() { "In split view".into() } else { String::new() }, tip: tip(t),
            click: Some(Rc::new(move || a.0.activate(&a.1))), middle: Some(Rc::new(move || b.0.close_tab(&b.1, true))), right: Some(Rc::new(move || { menus::at_mouse(c.0.hwnd(), c.0.private, c.0.tab_menu(&c.1)); })),
            press: Some(Rc::new(move |x| { d.0.activate(&d.1); *d.0.strip.drag.borrow_mut() = { let y = d.0.surface().pressed.get(); Some(Drag { id: d.1.id, grab: x, start: left + x, x: left, y, down: y - top, top, moved: false, far: false }) } })), ..Default::default()
        });
    }

    /// Follows the pointer while a tab is being dragged, and swaps it with whichever tab it's over. Far enough from the row it comes loose into its own window, which then follows the pointer until it's let go or taken over another window's row.
    pub fn drag(&self, w: &Rc<Window>, x: f32, y: f32, done: bool) {
        let r = self.at.get(); let k = w.surface().scale(); let here = || { let mut p = windows::Win32::Foundation::POINT { x: (x * k).round() as i32, y: (y * k).round() as i32 }; let _ = unsafe { windows::Win32::Graphics::Gdi::ClientToScreen(w.hwnd(), &mut p) }; p };
        if done { let d = self.drag.borrow_mut().take(); let Some(d) = d.filter(|d| d.moved) else { return }; w.redraw(); if d.far { if w.tabs.borrow().len() == 1 { w.dropped(here()) } w.show_in_front(); w.focus_page(); session::changed() } return }
        if w.side().is_some() { return self.drag_side(w, x, y, here()) }
        // a sloppy click shouldn't pull a window out of being maximized
        let alone = w.tabs.borrow().len() == 1; let slack = if alone && w.maximized() { 12.0 } else { 5.0 }; let loose = y < r.y - TEAR || y > r.bottom() + TEAR;
        let (id, grab, held) = { let mut d = self.drag.borrow_mut(); let Some(d) = d.as_mut() else { return }; let from = d.y; if !d.moved && (x - d.start).abs() < slack && !(alone && (y - from).abs() >= slack) && !loose { return } d.moved = true; if alone { d.x = LEFT; d.far = true } (d.id, d.grab, from.clamp(4.0, 36.0)) };
        if alone { if w.full() { return } let p = here(); return match w.row_under(p) { Some(to) => pass(w, &to, id, grab, held), None => w.carry(p, LEFT + grab, held) } }
        if loose {
            let p = here(); let (cx, cy) = w.usual_size(); let Some(to) = crate::app::create_at(w.private, Some((p.x - ((LEFT + grab) * k) as i32, p.y - (held * k) as i32, cx, cy))) else { return };
            pass(w, &to, id, grab, held); return to.carry(p, LEFT + grab, held)
        }
        let l = bits(w); let normal = self.tab_width(&l, r.w); let Some(me) = l.iter().position(|b| matches!(b, Bit::Tab(t) if t.id == id)) else { return }; let Bit::Tab(t) = &l[me] else { return }; let width = if t.pinned.get() { PINNED } else { normal };
        let left = { let mut d = self.drag.borrow_mut(); let Some(d) = d.as_mut() else { return }; if d.grab > width { d.grab = width / 2.0 } d.x = (x - d.grab).clamp(r.x, (r.right() - width).max(r.x)); d.x };
        let mid = left - r.x + width / 2.0 + self.scroll.get(); let over = Self::spots(&l, normal).iter().position(|(x, bw)| mid >= *x && mid < x + bw + GAP).filter(|i| *i != me); let moved = over.is_some_and(|i| Self::onto(w, t, &l[i]));
        if moved { session::changed() } w.redraw();
    }

    /// A tab has been dragged over something else in the row. Says whether that changed anything.
    fn onto(w: &Rc<Window>, t: &Rc<Tab>, bit: &Bit) -> bool {
        let place = |t: &Tab, at: usize| { let mut l = w.tabs.borrow_mut(); if let Some(i) = l.iter().position(|x| x.id == t.id) { let t = l.remove(i); let at = at.min(l.len()); l.insert(at, t) } };
        match bit {
            Bit::Tab(o) if o.pinned.get() == t.pinned.get() => { place(t, w.index(o)); if !t.pinned.get() { w.settle(t) } true }
            // past a group's name: out of it, into it, or over all of it when it's folded
            Bit::Name(g, n) if !t.pinned.get() => {
                let first = w.tabs.borrow().iter().position(|x| x.is_in(g)).unwrap_or(0); let here = w.index(t);
                if t.is_in(g) { t.group.take(); place(t, first) } else if here > first { t.group.take(); place(t, first) } else if g.folded.get() { t.group.take(); place(t, first + n - 1) } else { *t.group.borrow_mut() = Some(g.clone()); place(t, first - 1) } true
            }
            _ => false,
        }
    }

    /// The same as `drag`, for tabs down the side. Pulled out sideways, a tab gets its own window.
    fn drag_side(&self, w: &Rc<Window>, x: f32, y: f32, here: windows::Win32::Foundation::POINT) {
        let r = self.at.get(); let k = w.surface().scale(); let alone = w.tabs.borrow().len() == 1; let slack = if alone && w.maximized() { 12.0 } else { 5.0 }; let loose = x > r.right() + TEAR * 1.5 || x < r.x - TEAR * 2.0;
        let (id, grab, down) = { let mut d = self.drag.borrow_mut(); let Some(d) = d.as_mut() else { return }; if !d.moved && (y - d.y).abs() < slack && !(alone && (x - d.start).abs() >= slack) && !loose { return } d.moved = true; if alone { d.far = true; d.top = Self::corner(w).1 } (d.id, d.grab, d.down.clamp(2.0, TALL - 2.0)) };
        let (cx, cy) = Self::corner(w); if alone { if w.full() { return } return match w.row_under(here) { Some(to) => pass(w, &to, id, grab, down), None => w.carry(here, cx + grab, cy + down) } }
        if loose { let (sx, sy) = w.usual_size(); let Some(to) = crate::app::create_at(w.private, Some((here.x - ((cx + grab) * k) as i32, here.y - ((cy + down) * k) as i32, sx, sy))) else { return }; pass(w, &to, id, grab, down); let (cx, cy) = Self::corner(&to); return to.carry(here, cx + grab, cy + down) }
        let l = bits(w); let Some(me) = l.iter().position(|b| matches!(b, Bit::Tab(t) if t.id == id)) else { return }; let Bit::Tab(t) = &l[me] else { return };
        let top = { let mut d = self.drag.borrow_mut(); let Some(d) = d.as_mut() else { return }; d.top = (y - d.down).clamp(r.y, (r.bottom() - TALL).max(r.y)); d.top }; let mid = top - r.y + TALL / 2.0 + self.scroll.get();
        let over = Self::rows(&l).iter().position(|(y, h)| mid >= *y && mid < y + h + STEP).filter(|i| *i != me); if over.is_some_and(|i| Self::onto(w, t, &l[i])) { session::changed() } w.redraw()
    }
}

/// Moves a tab to another window in the middle of a drag, and the pointer's hold on it too.
fn pass(from: &Rc<Window>, to: &Rc<Window>, id: u32, grab: f32, y: f32) {
    let t = from.tabs.borrow().iter().find(|t| t.id == id).cloned(); let Some(t) = t else { return }; from.strip.drag.borrow_mut().take(); from.surface().hold(None); from.surface().set_hot(None); from.give(&t, to);
    *to.strip.drag.borrow_mut() = { let top = Strip::corner(to).1; Some(Drag { id, grab: grab.min(180.0), start: 0.0, x: LEFT, y, down: y, top, moved: true, far: true }) }; to.surface().hold(Some(format!("tab{id}"))); unsafe { windows::Win32::UI::Input::KeyboardAndMouse::SetCapture(to.hwnd()); } to.redraw();
}

fn own_icon(t: &Tab) -> &'static str {
    if t.state.get() == State::Crashed { return "circle-alert" } if t.private && t.is_internal() { return "eye-off" } let u = t.url.borrow(); if !u.starts_with("starzline://") { return if u.is_empty() { "mark" } else { "globe" } }
    match Url::parse(&u).ok().and_then(|u| u.host_str().map(str::to_string)).as_deref() { Some("settings") => "settings", Some("history") => "history", Some("bookmarks") => "bookmark", Some("downloads") => "download", Some("memory") => "gauge", Some("extensions") => "puzzle", _ => "mark" }
}
fn tip(t: &Tab) -> String {
    let mut s = t.display_title(); let host = omnibox::host_of(&t.url.borrow()); if !t.is_internal() && !host.is_empty() { s += "\n"; s += &host }
    match t.state.get() { State::Suspended if t.before.get() > 0 => s += &format!("\nSuspended. It was using {}.", shell::size(t.before.get() as f64)), State::Suspended if !t.loading.get() => s += "\nNot loaded yet, so it's using no memory.", State::Frozen => s += "\nPaused in the background", State::Crashed => s += "\nThis page crashed", _ => {} } s
}

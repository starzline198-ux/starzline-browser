//! What can be done with a group of tabs, and the panel for naming one.
use super::gfx::{Rect, font};
use super::input::{self, Edit};
use super::menus::{Item, item};
use super::popup::{self, Place, Popup};
use super::surface::{El, act};
use super::theme;
use super::window::Window;
use crate::app;
use crate::core::{groups::{COLOURS, Group, SavedGroup}, omnibox, session::{self, Gone, SavedWindow}};
use crate::engine::{lifecycle, tab::Tab};
use std::cell::RefCell;
use std::rc::Rc;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_RETURN;

/// What to call a group that has no name.
pub fn title(g: &Group, n: usize) -> String { let s = g.name.borrow().trim().to_string(); if !s.is_empty() { s } else if n == 1 { "Group of 1 tab".into() } else { format!("Group of {n} tabs") } }

impl Window {
    /// The window's groups, in order.
    pub fn groups(&self) -> Vec<Rc<Group>> { let mut l: Vec<Rc<Group>> = vec![]; for t in self.tabs.borrow().iter() { if let Some(g) = &*t.group.borrow() && !l.iter().any(|x| Rc::ptr_eq(x, g)) { l.push(g.clone()) } } l }
    pub fn in_group(&self, g: &Rc<Group>) -> Vec<Rc<Tab>> { self.tabs.borrow().iter().filter(|t| t.is_in(g)).cloned().collect() }
    /// The group a saved tab was in: the one that's here, or made again.
    pub fn group_like(&self, s: &SavedGroup) -> Rc<Group> { self.groups().into_iter().find(|g| g.id == s.id).unwrap_or_else(|| Group::from(s)) }
    fn regrouped(self: &Rc<Self>) { self.redraw(); session::changed(); lifecycle::wake() }

    pub fn new_group(self: &Rc<Self>, t: &Rc<Tab>) {
        let used: Vec<_> = self.groups().iter().map(|g| g.colour.get()).collect(); let c = COLOURS[1..].iter().find(|c| !used.contains(c)).unwrap_or(&COLOURS[1]); let g = Group::new(c); self.join(t, Some(&g)); self.surface().render(); self.show_group(&g)
    }
    /// Puts a tab in a group, or takes it out of the one it's in.
    pub fn join(self: &Rc<Self>, t: &Rc<Tab>, g: Option<&Rc<Group>>) {
        // out of a group means just after it, so the rest stay together
        let at = { let l = self.tabs.borrow(); match g { Some(_) => l.len(), None => { let own = t.group.borrow().clone(); own.and_then(|g| l.iter().rposition(|x| x.is_in(&g))).map_or(0, |i| i + 1) } } }; let here = self.index(t);
        t.pinned.set(false); *t.group.borrow_mut() = g.cloned(); let at = if g.is_some_and(|g| self.in_group(g).len() == 1) { here } else { at }; self.put(t, at); if t.is_active() && let Some(g) = g { g.folded.set(false) } self.regrouped()
    }
    /// The tabs stay, without the group.
    pub fn ungroup(self: &Rc<Self>, g: &Rc<Group>) { for t in self.in_group(g) { t.group.take(); } self.regrouped() }
    /// Closes its tabs. Ctrl+Shift+T brings all of them back together.
    pub fn close_group(self: &Rc<Self>, g: &Rc<Group>) {
        let l = self.in_group(g); if l.len() == self.tabs.borrow().len() { return self.close() } let Some(at) = l.first().map(|t| self.index(t)) else { return };
        let what = SavedWindow { active: l.iter().position(|t| t.is_active()).unwrap_or(0) as i32, tabs: l.iter().filter(|t| { let u = t.address(); omnibox::is_web_url(&u) || u.starts_with("file:") }).map(|t| t.save()).collect() }; if !what.tabs.is_empty() { self.keep_closed(Gone { what, at: Some(at as u32), time: crate::core::now(), home: self.id, id: 0 }) }
        for t in l { self.drop_tab(&t, false) }
    }
    /// Hides its tabs behind its name, or shows them. Put away like this they also go to sleep sooner.
    pub fn fold(self: &Rc<Self>, g: &Rc<Group>) {
        let on = !g.folded.get(); if on && self.active().is_some_and(|t| t.is_in(g)) {
            let l = self.tabs.borrow().clone(); let i = l.iter().rposition(|t| t.is_in(g)).unwrap_or(0); let other = l[i + 1..].iter().chain(l[..i].iter().rev()).find(|t| !t.is_in(g) && !t.folded()).or_else(|| l.iter().find(|t| !t.is_in(g))).cloned();
            match other { Some(t) => self.activate(&t), None => { self.open_tab(Some("starzline://newtab/"), true, None); } }
        }
        g.folded.set(on); self.strip.folding(); self.regrouped()
    }
    pub fn group_out(self: &Rc<Self>, g: &Rc<Group>) {
        let l = self.in_group(g); if l.is_empty() || l.len() == self.tabs.borrow().len() { return } let Some(w) = app::create_at(self.private, None) else { return }; let front = l.iter().find(|t| t.is_active()).unwrap_or(&l[0]).clone(); g.folded.set(false); for t in &l { self.hand_over(t, &w, true) } w.activate(&front); w.focus_page()
    }

    /// The part of a tab's menu about groups.
    pub fn group_items(self: &Rc<Self>, t: &Rc<Tab>) -> Vec<Item> {
        let own = t.group.borrow().clone(); let others: Vec<_> = self.groups().into_iter().filter(|g| own.as_ref().is_none_or(|o| !Rc::ptr_eq(o, g))).collect(); let fresh = { let (w, t) = (self.clone(), t.clone()); move || w.new_group(&t) }; let mut l = vec![];
        if others.is_empty() { l.push(item("group", "Add to new group", "", fresh)) } else {
            let mut sub = vec![item("plus", "New group", "", fresh), super::menus::line()]; sub.extend(others.into_iter().map(|g| { let n = self.in_group(&g).len(); let (w, t, name) = (self.clone(), t.clone(), title(&g, n)); item("", name, "", move || w.join(&t, Some(&g))) })); l.push(Item { text: "Add to group".into(), icon: "group", sub, ..Default::default() })
        }
        if own.is_some() { let (w, t) = (self.clone(), t.clone()); l.push(item("ungroup", "Remove from group", "", move || w.join(&t, None))) } l
    }

    /// Its name, its colour, and what can be done with it.
    pub fn show_group(self: &Rc<Self>, g: &Rc<Group>) {
        let me: Rc<RefCell<Option<Rc<Edit>>>> = Default::default(); let (e1, g1) = (me.clone(), g.clone());
        let Some(p) = self.panel(&format!("g{}", g.id), Place::Left, move |ui, w| {
            const WIDE: f32 = 276.0; let p = ui.p; let g = &g1; let Some(e) = e1.borrow().clone() else { return ui.want(WIDE, 240.0) }; input::boxed(ui, &e, "groupname", "Group name", Rect::new(14.0, 14.0, WIDE - 28.0, 33.0)); let step = (WIDE - 28.0) / COLOURS.len() as f32;
            for (i, c) in COLOURS.iter().enumerate() {
                let r = Rect::new(14.0 + i as f32 * step, 56.0, step, 30.0); let on = g.colour.get() == *c; let id = format!("colour{c}"); let k = ui.lit(&id, true); let (x, y) = (r.x + r.w / 2.0, r.y + 15.0); let ink = theme::group_colour(c, p.dark).0; if on { ui.pen.dot(x, y, 11.5, ink); ui.pen.dot(x, y, 9.5, p.raised) } ui.pen.dot(x, y, 7.5 + k, ink);
                let name = format!("{}{}", c[..1].to_uppercase(), &c[1..]); let (g, w, c) = (g.clone(), w.clone(), *c); ui.add(El { rect: r, hand: true, focusable: true, selected: on, tip: name.clone(), ..act(id, name, move || { g.colour.set(c); w.redraw(); popup::redraw_all(); session::changed() }) })
            }
            let mut y = 94.0; let all = w.in_group(g).len() == w.tabs.borrow().len(); type Do = fn(&Rc<Window>, &Rc<Group>);
            let rows: [(&'static str, &str, bool, Do); 4] = [("plus", "New tab in group", false, |w, g| { let i = w.tabs.borrow().iter().rposition(|t| t.is_in(g)).map_or(0, |i| i + 1); w.open_at("starzline://newtab/", i, Some(g)); w.address.focus_all() }), ("app-window", "Move group to new window", all, |w, g| w.group_out(g)), ("ungroup", "Ungroup", false, |w, g| w.ungroup(g)), ("x", "Close group", false, |w, g| w.close_group(g))];
            for (icon, name, off, f) in rows { let r = Rect::new(7.0, y, WIDE - 14.0, 32.0); y += 32.0; let k = if off { 0.4 } else { 1.0 }; let (w1, g1) = (w.clone(), g.clone()); ui.row(r, false, El { off, focusable: true, ..act(name, name, move || { popup::close_all(); f(&w1, &g1) }) }); ui.pen.icon(icon, Rect::new(r.x + 10.0, r.y, 16.0, r.h), 15.0, p.text2.fade(k)); ui.line(name, Rect::new(r.x + 38.0, r.y, r.w - 46.0, r.h), font(13.0), p.text.fade(k)); }
            ui.want(WIDE, y + 8.0)
        }) else { return };
        let Some(e) = Edit::new(p.surface.hwnd(), "Name this group", 13.0, false) else { return }; e.set(&g.name.borrow()); let q: std::rc::Weak<Popup> = Rc::downgrade(&p); *e.on_focus.borrow_mut() = Some(Rc::new(move |_| if let Some(p) = q.upgrade() { p.redraw() })); *e.on_key.borrow_mut() = Some(Rc::new(|k| { if k == VK_RETURN.0 { popup::close_all() } k == VK_RETURN.0 }));
        let (g1, e1, w1) = (g.clone(), Rc::downgrade(&e), Rc::downgrade(self)); *e.on_change.borrow_mut() = Some(Rc::new(move || if let Some(e) = e1.upgrade() { *g1.name.borrow_mut() = e.text().chars().take(60).collect(); if let Some(w) = w1.upgrade() { w.redraw() } session::changed() }));
        *me.borrow_mut() = Some(e.clone()); let me = me.clone(); p.on_closed(move || { me.borrow_mut().take(); }); p.show(); e.focus(); e.select_all()
    }
}

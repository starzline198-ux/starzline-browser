//! The address and search box, with its suggestion list.
use super::gfx::{Rect, font, measure};
use super::input::{self, Edit};
use super::popup::{Kind, Place, Popup};
use super::surface::{El, Role, Ui, act};
use super::window::Window;
use super::menus;
use crate::core::{bookmarks, favicons, history, omnibox::{self, Resolved}, session, settings, suggest::{self, Suggestion}};
use crate::exec;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use url::Url;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub struct Address { win: RefCell<Weak<Window>>, edit: RefCell<Option<Rc<Edit>>>, items: RefCell<Vec<Suggestion>>, selected: Cell<usize>, typed: RefCell<String>, plain: Cell<bool>, asked: Cell<u32>, list: RefCell<Option<Rc<Popup>>>, editing: Cell<u32>, at: Cell<Rect>, /// What the search engine last suggested, kept while it still fits so the list doesn't shrink and grow with each letter.
    online: RefCell<Vec<String>> }
impl Default for Address { fn default() -> Self { Self { win: Default::default(), edit: Default::default(), items: Default::default(), selected: Cell::new(0), typed: Default::default(), plain: Cell::new(false), asked: Cell::new(0), list: Default::default(), editing: Cell::new(0), at: Default::default(), online: Default::default() } } }

fn full_url(w: &Window) -> String { let u = w.active().map(|t| t.address()).unwrap_or_default(); if omnibox::display(&u).is_empty() { String::new() } else { u } }
/// The sign shown for how far a page can be trusted, and whether that's a warning.
pub fn safety(t: &crate::engine::tab::Tab) -> (&'static str, bool) {
    let u = t.address(); let web = omnibox::is_web_url(&u); let warn = web && (u.starts_with("http:") || crate::engine::tab::bad_certificate(&omnibox::host_of(&u))) && !is_local(&u);
    (if omnibox::display(&u).is_empty() { "search" } else if t.is_internal() { "mark" } else if warn { "triangle-alert" } else if web && u.starts_with("https:") { "lock" } else { "info" }, warn)
}
/// A site's name in the room there is. When it's too long the start goes, so "accounts.google.com.something.evil.com" can't pass for Google.
pub fn fit(site: &str, f: super::gfx::Font, room: f32) -> String {
    if measure(site, f).0 <= room { return site.into() } let mut c = site.chars(); while c.next().is_some() && measure(&format!("…{}", c.as_str()), f).0 > room {} format!("…{}", c.as_str())
}
fn is_local(u: &str) -> bool { Url::parse(u).ok().is_some_and(|u| match u.host() { Some(url::Host::Ipv4(a)) => a.is_loopback(), Some(url::Host::Ipv6(a)) => a.is_loopback(), Some(url::Host::Domain(d)) => d == "localhost" || d.ends_with(".localhost"), None => false }) }

/// Marks a suggestion that came from the search engine. Never shown.
const ONLINE: &str = "\u{200b}";
impl Address {
    pub fn attach(&self, w: &Rc<Window>) {
        *self.win.borrow_mut() = Rc::downgrade(w); let Some(e) = Edit::new(w.hwnd(), "Address and search bar", 13.5, false) else { return };
        let on = |f: fn(&Rc<Window>)| { let w = Rc::downgrade(w); Rc::new(move || if let Some(w) = w.upgrade() { f(&w) }) };
        *e.on_change.borrow_mut() = Some(on(|w| w.address.changed(w))); *e.on_menu.borrow_mut() = Some(on(|w| w.address.menu(w)));
        let me = Rc::downgrade(w); *e.on_focus.borrow_mut() = Some(Rc::new(move |on| if let Some(w) = me.upgrade() { w.address.focus_changed(&w, on) }));
        let me = Rc::downgrade(w); *e.on_key.borrow_mut() = Some(Rc::new(move |k| me.upgrade().is_some_and(|w| w.address.key(&w, k)))); *self.edit.borrow_mut() = Some(e);
    }
    fn edit(&self) -> Option<Rc<Edit>> { self.edit.borrow().clone() }
    pub fn focused(&self) -> bool { self.edit().is_some_and(|e| e.focused()) }
    pub fn focus_all(&self) { if let Some(e) = self.edit() { e.focus(); e.select_all() } }
    pub fn rect(&self) -> Rect { self.at.get() }
    pub fn drop_edit(&self) { self.close(); self.edit.take(); }

    fn focus_changed(&self, w: &Rc<Window>, on: bool) {
        if on { w.web_focus.set(false); self.editing.set(w.active().map_or(0, |t| t.id)); let u = full_url(w); if let Some(e) = self.edit() { e.set(&u); *self.typed.borrow_mut() = u; e.select_all() } } else { self.asked.set(self.asked.get() + 1); self.close() } w.redraw();
    }
    /// The active tab or its address changed. Never overwrites what someone is typing.
    pub fn refresh(&self, w: &Rc<Window>) {
        let Some(t) = w.active() else { return }; if self.focused() && self.editing.get() != t.id && let Some(e) = self.edit() { self.editing.set(t.id); let u = full_url(w); e.set(&u); *self.typed.borrow_mut() = u; e.select_all(); self.close() }
    }

    pub fn draw(&self, ui: &mut Ui, w: &Rc<Window>, r: Rect) {
        self.at.set(r); let (Some(t), Some(e)) = (w.active(), self.edit()) else { return }; let on = e.focused(); let p = ui.p; let u = t.address(); let d = omnibox::display(&u); let web = omnibox::is_web_url(&u);
        let near = ui.lit("address", !on); ui.pen.fill(r, 10.0, p.field.mix(p.text, 0.045 * near)); let k = ui.glide("ring", if on { 1.0 } else { 0.0 }, 130.0); if k > 0.0 { ui.pen.outline(r.inset(-1.0), 11.0, 2.0, p.accent.fade(k)) }
        let (icon, warn) = safety(&t);
        let words = if warn { measure("Not secure", font(12.0)).0 + 8.0 } else { 0.0 }; let site = Rect::new(r.x + 4.0, r.y + (r.h - 26.0) / 2.0, 28.0 + words, 26.0); let c = if warn { p.danger } else if t.is_internal() && !d.is_empty() { p.accent_text } else { p.text2 }; let win = w.clone();
        ui.icon_button(site, "", 14.0, c, El { off: !web, help: if warn { "Not secure" } else if web { "Secure connection" } else { "" }.into(), ..act("site", "Site information", move || win.show_site_info()) });
        let ir = Rect::new(site.x, site.y, 28.0, 26.0); if icon == "mark" { ui.pen.solid(icon, ir, 14.0, c) } else { ui.pen.icon(icon, ir, 14.0, c) } if warn { ui.line("Not secure", Rect::new(site.x + 26.0, site.y, words, 26.0), font(12.0), c); }
        let x = site.right() + 4.0; let z = w.zoom(); let sized = web && (z - crate::core::zoom::usual()).abs() > 0.005; let key = web && t.signin.get(); let end = r.right() - if sized { 88.0 } else if web { 38.0 } else { 10.0 } - if key { 32.0 } else { 0.0 }; let mid = Rect::new(x, r.y, (end - x).max(10.0), r.h); let hint = format!("Search {} or type an address", settings::engine_name());
        if on { if *e.hint.borrow() != hint { *e.hint.borrow_mut() = hint } e.put(mid, ui.scale, p.text, p.field, p.text2); e.show(true) }
        else {
            e.show(false); if d.is_empty() { ui.line(&hint, mid, font(13.5), p.text2); }
            else { let cut = if web { d.find('/').unwrap_or(d.len()) } else { d.len() }; let mut site = d[..cut].to_string();
                if web { site = fit(&site, font(13.5), mid.w) }
                let used = ui.line(&site, mid, font(13.5), p.text); if cut < d.len() && used < mid.w - 12.0 { ui.line(&d[cut..], Rect::new(mid.x + used, mid.y, mid.w - used, mid.h), font(13.5), p.text2); } }
        }
        let win = w.clone(); let b = e.clone(); ui.add(El { id: "address".into(), rect: mid, role: Role::Edit, name: "Address and search bar".into(), auto: "Address", focusable: true, value: if on { String::new() } else { full_url(w) }, edit: Some(e), text_cursor: true, press: Some(Rc::new(move |_| if !b.focused() { win.address.focus_all() })), ..Default::default() });
        if key { let win = w.clone(); ui.icon_button(Rect::new(end + 2.0, r.y + (r.h - 26.0) / 2.0, 30.0, 26.0), "key-round", 15.0, p.accent_text, El { tip: "Fill in a saved sign-in".into(), ..act("signins", "Saved sign-ins", move || win.show_signins(true)) }) }
        if sized { let b = Rect::new(r.right() - 84.0, r.y + (r.h - 26.0) / 2.0, 48.0, 26.0); let say = format!("{}%", (z * 100.0).round()); let win = w.clone(); ui.icon_button(b, "", 15.0, p.text2, El { tip: "Zoomed. Click to go back to the usual size".into(), ..act("zoomed", format!("Zoom {say}"), move || win.run("zoomReset")) }); ui.line_mid(&say, b, font(12.0), p.text2) }
        if web { let marked = bookmarks::root().by_url(&u).is_some(); let b = Rect::new(r.right() - 34.0, r.y + (r.h - 26.0) / 2.0, 30.0, 26.0); let win = w.clone(); ui.icon_button(b, "", 15.0, p.text2, El { tip: format!("Bookmark this page ({})", menus::pretty(&crate::core::commands::keys_for("bookmark"))), ..act("star", "Bookmark this page", move || win.run("bookmark")) }); let v = ui.glide("starred", if marked { 1.0 } else { 0.0 }, 420.0); ui.pen.icon_filled("star", b, 15.0 * (1.0 + 0.35 * (v * std::f32::consts::PI).sin()), if marked { p.accent } else { p.text2 }, marked.then_some(p.accent)) }
        if let Some(l) = &*self.list.borrow() { l.move_to(w.surface().to_screen(r)) }
    }

    fn menu(&self, w: &Rc<Window>) {
        let Some(e) = self.edit() else { return }; let clip = input::clipboard().trim().replace('\r', "").replace('\n', " "); let (a, b) = e.selection(); let none = a == b; let f = |g: fn(&Edit)| { let e = e.clone(); move || g(&e) }; let win = w.clone(); let r = omnibox::resolve(&clip, false); let what = if !clip.is_empty() && !r.search { "Paste and go" } else { "Paste and search" };
        menus::at_mouse(w.hwnd(), w.private, vec![menus::item("", "Cut", "Ctrl+X", f(Edit::cut)).off_if(none), menus::item("copy", "Copy", "Ctrl+C", f(Edit::copy)).off_if(none), menus::item("clipboard", "Paste", "Ctrl+V", f(Edit::paste)).off_if(clip.is_empty()), menus::item("", what, "", move || win.address.go(&win, r.clone(), false)).off_if(clip.is_empty()), menus::line(), menus::item("", "Select all", "Ctrl+A", f(Edit::select_all))]);
    }

    // ---------- suggestions ----------

    fn changed(&self, w: &Rc<Window>) {
        let (Some(e), Some(t)) = (self.edit(), w.active()) else { return }; let now = e.text(); let (a, b) = e.selection(); let len = now.encode_utf16().count(); let was = self.typed.replace(now.clone()); let grew = now.len() > was.len() && a == b && a == len; self.asked.set(self.asked.get() + 1);
        if now.trim().is_empty() { return self.close() }
        let items = if t.private { suggest::local(&now, &[]).into_iter().filter(|i| i.kind != suggest::Kind::History).collect() } else { let open: Vec<_> = w.tabs.borrow().iter().filter(|x| x.id != t.id && omnibox::is_web_url(&x.url.borrow())).map(|x| (x.id, x.display_title(), x.address())).collect(); suggest::local(&now, &open) }; *self.items.borrow_mut() = items; if !t.private { let l = now.trim_start().to_lowercase(); let keep: Vec<String> = self.online.borrow().iter().filter(|m| m.to_lowercase().starts_with(&l)).cloned().collect(); self.add_online(keep) }
        if grew && !self.plain.get() { self.complete(&e, &now) } self.selected.set(0); self.show(w); if !t.private && suggest::may_send(&now) { self.fetch(w, now) }
    }
    /// Finishes "yout" to "youtube.com" when it's somewhere you've been.
    fn complete(&self, e: &Edit, now: &str) {
        let t = now.trim(); if t.contains([' ', '/']) || t.is_empty() { return } let hit = self.items.borrow().iter().filter(|i| matches!(i.kind, suggest::Kind::History | suggest::Kind::Bookmark)).find(|i| omnibox::host_of(&i.url).to_lowercase().starts_with(&t.to_lowercase())).cloned(); let Some(hit) = hit else { return };
        let h = omnibox::host_of(&hit.url); let (Some(rest), Some(root)) = (h.get(t.len()..), omnibox::origin(&hit.url)) else { return }; self.items.borrow_mut().insert(0, Suggestion { kind: suggest::Kind::Go, text: h.clone(), detail: "Go to address".into(), url: root, tab: 0 }); let n = now.encode_utf16().count(); e.hold(|| { e.set(&format!("{now}{rest}")); e.select(n, n + rest.encode_utf16().count()) });
    }
    fn add_online(&self, more: Vec<String>) {
        let mut items = self.items.borrow_mut(); let mut known: Vec<String> = items.iter().filter(|i| i.kind == suggest::Kind::Search).map(|i| i.text.to_lowercase()).collect(); let extra: Vec<_> = more.into_iter().filter(|m| { let l = m.to_lowercase(); let new = !known.contains(&l); known.push(l); new }).map(|m| Suggestion { kind: suggest::Kind::Search, url: settings::search_url(&m), text: m, detail: ONLINE.into(), tab: 0 }).collect(); let at = items.len().min(4); items.splice(at..at, extra);
    }
    fn fetch(&self, w: &Rc<Window>, q: String) {
        let me = self.asked.get(); let w = Rc::downgrade(w);
        exec::spawn(async move {
            exec::sleep(90).await; let still = |w: &Weak<Window>| w.upgrade().filter(|w| w.address.asked.get() == me && w.address.focused()); if still(&w).is_none() { return } let more = suggest::online(q).await; let Some(w) = still(&w) else { return }; let a = &w.address; if more.is_empty() { return } *a.online.borrow_mut() = more.clone(); a.items.borrow_mut().retain(|i| i.kind != suggest::Kind::Search || i.detail != ONLINE); a.add_online(more); a.show(&w);
        });
    }

    fn show(&self, w: &Rc<Window>) {
        self.items.borrow_mut().truncate(9); let n = self.items.borrow().len(); if n == 0 || !self.focused() { return self.close() } self.selected.set(self.selected.get().min(n - 1)); let open = self.list.borrow().clone(); if let Some(p) = open && p.is_open() { return p.redraw() } let me = Rc::downgrade(w);
        let p = Popup::open(w.hwnd(), w.private, Kind::List, Place::Left, w.surface().to_screen(self.at.get()), (w.hwnd(), "address"), move |ui| if let Some(w) = me.upgrade() { w.address.draw_list(ui, &w) }); if let Some(p) = &p { p.show() } *self.list.borrow_mut() = p;
    }
    fn draw_list(&self, ui: &mut Ui, w: &Rc<Window>) {
        let items = self.items.borrow().clone(); let wide = self.at.get().w; ui.want(wide, items.len() as f32 * 36.0 + 10.0); let p = ui.p;
        for (n, i) in items.into_iter().enumerate() {
            use suggest::Kind::*; let r = Rect::new(5.0, 5.0 + n as f32 * 36.0, ui.w - 10.0, 36.0); let (win, it) = (w.clone(), i.clone());
            ui.row(r, n == self.selected.get(), El { id: format!("s{n}"), role: Role::Item, name: i.text.clone(), hand: true, press: Some(Rc::new(move |_| { let (win, it) = (win.clone(), it.clone()); let new = input::ctrl(); exec::post(move || win.address.pick(&win, it, new)) })), ..Default::default() });
            let ir = Rect::new(r.x + 10.0, r.y, 16.0, r.h); let pic = if i.kind == Search { None } else { favicons::get(&i.url) }; match pic { Some(f) => ui.site_icon(&f, ir.center(16.0, 16.0), 1.0), None => ui.pen.icon(match i.kind { Search => "search", History => "clock", Bookmark => "star", Tab => "app-window", Go => "globe" }, ir, 15.0, p.text2) }
            let used = ui.line(&i.text, Rect::new(r.x + 38.0, r.y, (wide * 0.6).max(120.0).min(r.w - 48.0), r.h), font(13.5), p.text); let x = r.x + 48.0 + used; if r.right() - 10.0 - x > 20.0 && !i.detail.is_empty() && i.detail != ONLINE { ui.line(&i.detail, Rect::new(x, r.y, r.right() - 10.0 - x, r.h), font(12.5), if i.kind == Tab { p.accent_text } else { p.text2 }); }
        }
    }
    pub fn close(&self) { let p = self.list.borrow_mut().take(); if let Some(p) = p { p.close() } self.items.borrow_mut().clear(); self.selected.set(0) }
    fn is_open(&self) -> bool { self.list.borrow().as_ref().is_some_and(|p| p.is_open()) }

    fn key(&self, w: &Rc<Window>, k: u16) -> bool {
        let Some(e) = self.edit() else { return false }; let v = VIRTUAL_KEY(k); self.plain.set(v == VK_BACK || v == VK_DELETE);
        match v {
            VK_DOWN | VK_UP => {
                if !self.is_open() { if !e.text().is_empty() && v == VK_DOWN { self.typed.borrow_mut().clear(); self.changed(w) } return true }
                let n = self.items.borrow().len(); let s = (self.selected.get() + if v == VK_DOWN { 1 } else { n - 1 }) % n; self.selected.set(s); let i = self.items.borrow()[s].clone(); e.set(&if i.kind == suggest::Kind::Search || s == 0 { i.text } else { omnibox::display(&i.url) }); e.caret_to_end(); if let Some(p) = &*self.list.borrow() { p.redraw() } true
            }
            VK_DELETE if input::shift() && self.is_open() => {
                let s = self.selected.get(); let i = self.items.borrow()[s].clone(); if i.kind != suggest::Kind::History { return false } history::delete_url(&i.url); session::forget_urls(&[i.url]); self.items.borrow_mut().remove(s); self.selected.set(s.min(self.items.borrow().len().saturating_sub(1))); self.show(w); true
            }
            VK_ESCAPE => { if self.is_open() { self.close(); let u = full_url(w); e.set(&u); *self.typed.borrow_mut() = u; e.select_all() } else { w.focus_page() } true }
            VK_RETURN => {
                let new = input::alt(); let now = e.text(); if now.trim().is_empty() { return true } if input::ctrl() { let t = self.typed.borrow().clone(); self.go(w, omnibox::resolve(&t, true), new); return true }
                if self.is_open() { let s = self.selected.get(); let i = self.items.borrow().get(s).cloned(); if let Some(i) = i { if s > 0 { self.pick(w, i, new); return true } if i.kind == suggest::Kind::Go && i.text == now { self.go(w, Resolved { url: i.url, search: false, guessed: false }, new); return true } } }
                self.go(w, omnibox::resolve(&now, false), new); true
            }
            _ => false,
        }
    }
    fn pick(&self, w: &Rc<Window>, i: Suggestion, new: bool) {
        if i.kind == suggest::Kind::Tab { let t = w.tabs.borrow().iter().find(|t| t.id == i.tab).cloned(); if let Some(t) = t { self.close(); w.activate(&t); return w.focus_page() } }
        self.go(w, if i.kind == suggest::Kind::Go { omnibox::resolve(&i.url, false) } else { Resolved { search: i.kind == suggest::Kind::Search, url: i.url, guessed: false } }, new)
    }
    fn go(&self, w: &Rc<Window>, r: Resolved, new: bool) { self.close(); if new { w.open_tab(Some(&r.url), true, None); } else if let Some(t) = w.active() { t.go(r, true) } w.focus_page() }
}

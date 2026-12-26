//! The Orb side panel. Drawn natively, so opening it starts no web process.
use super::gfx::{Align, Font, Rect, Text, font, layout};
use super::input::{self, Edit};
use super::menus;
use super::surface::{El, Role, Surface, Ui, act, button_width};
use super::theme::Color;
use super::window::Window;
use crate::ai::agent::{Agent, Approval, View};
use crate::ai::client::{self, STOPPED, Stop};
use crate::ai::files::Made;
use crate::core::{downloads, omnibox, paths::log, shell};
use crate::exec::{self, Give, Later, later};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Instant;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::*;

type Question = Rc<RefCell<Option<Give<Approval>>>>;
enum Line { Hello, Mine(String), Said(String), Step(&'static str, String), Note(String, bool), Wait, File(Rc<Made>, Option<String>), Ask(String, bool, Question) }
pub struct Orb { me: Weak<Orb>, win: Weak<Window>, surface: RefCell<Option<Rc<Surface>>>, edit: RefCell<Option<Rc<Edit>>>, agent: RefCell<Option<Rc<Agent>>>, log: RefCell<Vec<Line>>, scroll: Cell<f32>, stick: Cell<bool>, most: Cell<f32>, running: RefCell<Option<Stop>>, since: Cell<Instant>, turn: Cell<u32> }

const PAD: f32 = 16.0;
impl Orb {
    pub fn new(w: &Rc<Window>) -> Option<Rc<Self>> {
        let o = Rc::new_cyclic(|me| Self { me: me.clone(), win: Rc::downgrade(w), surface: Default::default(), edit: Default::default(), agent: Default::default(), log: Default::default(), scroll: Cell::new(0.0), stick: Cell::new(true), most: Cell::new(0.0), running: Default::default(), since: Cell::new(Instant::now()), turn: Cell::new(0) });
        let me = o.me.clone(); let s = Surface::new(Some(w.hwnd()), "Orb", WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, Default::default(), (0, 0, 10, 10), w.private, None, move |ui| if let Some(o) = me.upgrade() { o.draw(ui) })?;
        let me = o.me.clone(); *s.wheel.borrow_mut() = Some(Rc::new(move |_, d| if let Some(o) = me.upgrade() { let y = (o.scroll.get() - d * 80.0).clamp(0.0, o.most.get()); o.scroll.set(y); o.stick.set(y >= o.most.get() - 2.0); o.redraw() })); let e = Edit::new(s.hwnd(), "Message Orb", 13.0, true)?; *e.hint.borrow_mut() = "Ask Orb anything".into();
        let me = o.me.clone(); *e.on_change.borrow_mut() = Some(Rc::new(move || if let Some(o) = me.upgrade() { o.redraw() })); let me = o.me.clone(); *e.on_key.borrow_mut() = Some(Rc::new(move |k| { if k != VK_RETURN.0 || input::shift() || input::ctrl() || input::alt() { return false } if let Some(o) = me.upgrade() && o.running.borrow().is_none() { o.send_typed() } true })); let me = o.win.clone(); *e.on_focus.borrow_mut() = Some(Rc::new(move |on| if on && let Some(w) = me.upgrade() { w.web_focus.set(false) }));
        *o.surface.borrow_mut() = Some(s); *o.edit.borrow_mut() = Some(e); o.reset(); Some(o)
    }
    pub fn surface(&self) -> Rc<Surface> { self.surface.borrow().clone().expect("the panel has been made") }
    pub fn hwnd(&self) -> HWND { self.surface.borrow().as_ref().map(|s| s.hwnd()).unwrap_or_default() }
    pub fn redraw(&self) { if let Some(s) = &*self.surface.borrow() { s.redraw() } }
    pub fn has_focus(&self) -> bool { let f = unsafe { GetFocus() }; !f.is_invalid() && (f == self.hwnd() || self.edit.borrow().as_ref().is_some_and(|e| e.hwnd() == f)) }
    pub fn focus(&self) { if client::ready() && let Some(e) = &*self.edit.borrow() { e.focus() } }
    pub fn shut(&self) { self.stop(); self.agent.take(); self.edit.take(); let s = self.surface.borrow_mut().take(); if let Some(s) = s { s.close() } client::release_local_model() }
    /// Stops what's running and withdraws any open question.
    fn stop(&self) { if let Some(s) = &*self.running.borrow() { s.stop() } self.log.borrow_mut().retain(|l| !matches!(l, Line::Ask(..))) }
    fn reset(self: &Rc<Self>) { self.stop(); self.running.take(); self.turn.set(self.turn.get() + 1); if let Some(w) = self.win.upgrade() { *self.agent.borrow_mut() = Some(Agent::new(&w, Rc::new(Voice { orb: self.me.clone(), turn: self.turn.get() }))) } *self.log.borrow_mut() = vec![Line::Hello]; self.scroll.set(0.0); self.stick.set(false); self.redraw() }

    fn send_typed(self: &Rc<Self>) { let t = self.edit.borrow().as_ref().map(|e| e.text()).unwrap_or_default(); self.send(t) }
    pub fn send(self: &Rc<Self>, text: String) {
        let text = text.trim().to_string(); if text.is_empty() || self.running.borrow().is_some() || !client::ready() { return } if let Some(e) = &*self.edit.borrow() { e.set("") } let Some(agent) = self.agent.borrow().clone() else { return };
        { let mut l = self.log.borrow_mut(); if matches!(l.first(), Some(Line::Hello)) { l.clear() } l.push(Line::Mine(text.clone())); l.push(Line::Wait) } let stop = Stop::default(); *self.running.borrow_mut() = Some(stop.clone()); self.since.set(Instant::now()); self.stick.set(true); self.redraw(); let (me, turn) = (self.clone(), self.turn.get());
        exec::spawn(async move {
            let r = agent.run(&text, stop).await; if me.turn.get() != turn { return } { let mut l = me.log.borrow_mut(); let waiting = l.iter().any(|x| matches!(x, Line::Wait)); l.retain(|x| !matches!(x, Line::Wait | Line::Ask(..)));
                match r { Ok(()) => if waiting { l.push(Line::Said("Done.".into())) }, Err(e) if e == STOPPED => l.push(Line::Note("Stopped.".into(), false)), Err(e) => l.push(Line::Note(e, true)) } } me.running.take(); me.redraw()
        });
    }

    // ---------- drawing ----------

    fn draw(self: &Rc<Self>, ui: &mut Ui) {
        let (Some(w), Some(e)) = (self.win.upgrade(), self.edit.borrow().clone()) else { return }; let p = ui.p; let busy = self.running.borrow().is_some(); let face = if busy { ui.again(); Some(self.since.get().elapsed().as_secs_f32()) } else { None }; let ready = client::ready();
        ui.pen.fill(Rect::new(0.0, 0.0, 1.0, ui.h), 0.0, p.line.fade(0.6)); let (mut top, wide) = (46.0, ui.w); let mut foot = ui.h;
        if ready {
            let lines = e.lines().clamp(1, 7) as f32; let high = (lines * e.line_height() + 18.0).max(40.0); let b = Rect::new(12.0, ui.h - 12.0 - high, wide - 24.0, high); foot = b.y - 28.0; let u = w.active().map(|t| t.address()).unwrap_or_default(); let s = if omnibox::is_web_url(&u) { format!("Can see {} when you ask about it", omnibox::host_of(&u)) } else { "Open a page to ask about it".into() }; ui.line(&s, Rect::new(16.0, b.y - 25.0, wide - 32.0, 20.0), font(11.5), p.text2);
            ui.pen.fill(b, 13.0, p.field); let inner = Rect::new(b.x + 13.0, b.y + 9.0, b.w - 60.0, high - 18.0); e.put(inner, ui.scale, p.text, p.field, p.text2); e.show(true); let e2 = e.clone(); ui.add(El { id: "message".into(), rect: Rect::new(b.x, b.y, b.w - 44.0, b.h), role: Role::Edit, name: "Message Orb".into(), focusable: true, edit: Some(e.clone()), text_cursor: true, press: Some(Rc::new(move |_| e2.focus())), ..Default::default() });
            let r = Rect::new(b.right() - 36.0, b.bottom() - 35.0, 30.0, 30.0); ui.pen.fill(r, 9.0, p.accent); let me = self.clone(); ui.icon_button(r, if busy { "square" } else { "arrow-up" }, if busy { 12.0 } else { 16.0 }, p.on_accent, act("send", if busy { "Stop" } else { "Send" }, move || if me.running.borrow().is_some() { me.stop() } else { me.send_typed() }));
        } else { e.show(false) }
        top += 2.0; let area = Rect::new(1.0, top, wide - 1.0, (foot - top).max(1.0)); if self.stick.get() { self.scroll.set(self.most.get()) } ui.clip(area); let y0 = top - self.scroll.get(); let end = if ready { self.draw_log(ui, y0) } else { self.draw_setup(ui, y0) }; ui.unclip(); let most = (end - y0 - area.h + 12.0).max(0.0); if (most - self.most.replace(most)).abs() > 0.5 { let me = self.me.clone(); exec::post(move || if let Some(o) = me.upgrade() { o.redraw() }) } if self.scroll.get() > most { self.scroll.set(most) }
        if most > 0.0 { let h = (area.h * area.h / (area.h + most)).max(28.0); ui.pen.fill(Rect::new(wide - 7.0, top + (area.h - h) * self.scroll.get() / most, 4.0, h), 2.0, p.text2.fade(0.35)) }
        ui.pen.orb(Rect::new(PAD, 11.0, 24.0, 24.0), &p, face); ui.line("Orb", Rect::new(49.0, 0.0, 100.0, 46.0), font(14.0).bold(), p.text); let mut x = wide - 38.0; let mut b = |ui: &mut Ui, icon, name: &'static str, f: Rc<dyn Fn()>| { ui.icon_button(Rect::new(x, 9.0, 30.0, 28.0), icon, 15.0, p.text, El { tip: name.into(), ..act(name, name, move || f()) }); x -= 31.0 };
        let (w1, w2, me) = (w.clone(), w.clone(), self.clone()); b(ui, "x", "Close Orb", Rc::new(move || w1.run("assistant"))); b(ui, "settings", "Assistant settings", Rc::new(move || w2.open_settings("assistant"))); b(ui, "pencil", "New chat", Rc::new(move || { me.reset(); me.focus() }));
    }
    fn draw_setup(self: &Rc<Self>, ui: &mut Ui, y0: f32) -> f32 {
        let p = ui.p; let w = ui.w - 2.0 * PAD - 2.0; let mut y = y0 + 20.0; ui.pen.orb(Rect::new(PAD, y, 76.0, 76.0), &p, None); y += 98.0; y += ui.para("Ask about a page, or have things done for you", PAD, y, w, font(17.0).bold(), p.text) + 8.0; y += ui.para("Orb can summarise what you're reading, click and type for you, and turn what's on a page into a file. It checks with you before it changes anything.", PAD, y, w, font(13.0).line(20.0), p.text2) + 16.0;
        let me = self.clone(); ui.text_button(PAD, y, 34.0, true, act("connect", "Connect for free", move || { let me = me.clone(); exec::spawn(async move { let Some(w) = me.win.upgrade() else { return }; let w1 = w.clone(); match client::connect(move |u| { w1.open_tab(Some(u), true, None); }).await { Ok(()) => { me.redraw(); me.focus() } Err(e) if e == STOPPED => {} Err(e) => w.toast(&e) } }) })); y += 42.0;
        let win = self.win.clone(); ui.text_button(PAD, y, 30.0, false, act("other", "Use another provider", move || if let Some(w) = win.upgrade() { w.open_settings("assistant") })); y += 44.0; y += ui.para("Free models come from OpenRouter, which needs a free account. You get about 50 requests a day. What you ask, and the text of pages you ask about, is sent to the company running the model, so don't use it with private pages.", PAD, y, w, font(12.0).line(18.5), p.text2); y
    }

    fn draw_log(self: &Rc<Self>, ui: &mut Ui, y0: f32) -> f32 {
        let p = ui.p; let w = ui.w - 2.0 * PAD - 2.0; let mut y = y0; let body = font(13.0).line(20.0); let log = self.log.borrow();
        for (n, l) in log.iter().enumerate() { match l {
            Line::Hello => {
                y += 16.0; ui.pen.orb(Rect::new(PAD, y, 52.0, 52.0), &p, None); y += 66.0; y += ui.para("What can I do for you?", PAD, y, w, font(17.0).bold(), p.text) + 8.0;
                for s in ["Summarise this page", "Put the items on this page in a spreadsheet", "Free up memory"] { let me = self.clone(); ui.text_button(PAD, y, 30.0, false, act(s, s, move || me.send(s.into()))); y += 38.0 }
            }
            Line::Mine(s) => { let t = layout(s, body, w - 60.0, true, Align::Left); let (tw, th) = t.size(); y += 14.0; let r = Rect::new(PAD + w - tw - 24.0, y, tw + 24.0, th + 16.0); ui.pen.fill(r, 13.0, p.field); ui.draw_text(r.x + 12.0, y + 8.0, &t, p.text); ui.note(s, r); y += r.h + 4.0 }
            Line::Said(s) => { y += 8.0; y += self.draw_words(ui, n, s, PAD, y, w, body) }
            Line::Step(icon, s) => { y += 8.0; ui.pen.icon(icon, Rect::new(PAD, y + 1.0, 14.0, 18.0), 14.0, p.accent_text); y += ui.para(s, PAD + 23.0, y, w - 23.0, font(12.5).line(19.0), p.text2) }
            Line::Note(s, bad) => { y += 8.0; y += ui.para(s, PAD, y, w, body, if *bad { p.danger } else { p.text2 }) }
            Line::Wait => { y += 8.0; y += ui.para("Thinking…", PAD, y, w, body, p.text2) }
            Line::File(f, saved) => {
                y += 10.0; let r = Rect::new(PAD, y, w, 56.0); ui.pen.fill(r, 12.0, p.field); let label = if saved.is_some() { "Show in folder" } else { "Download" }; let bw = button_width(label, true); let me = self.clone(); let name = if saved.is_some() { label.into() } else { format!("Download {}", f.name) }; let br = Rect::new(r.right() - bw - 10.0, r.y + 13.0, bw, 30.0);
                ui.wide_button(br, true, false, act(format!("file{n}"), label, move || me.save(n))); ui.rename_last(name); ui.pen.icon("file", Rect::new(r.x + 13.0, r.y, 20.0, r.h), 20.0, p.accent_text); let t = Rect::new(r.x + 44.0, r.y + 9.0, br.x - r.x - 52.0, 19.0); ui.line(&f.name, t, font(13.0), p.text); ui.note(&f.name, t); let t = Rect { y: r.y + 28.0, h: 18.0, ..t }; ui.line(&f.about, t, font(12.0), p.text2); ui.note(&f.about, t); y += r.h + 2.0
            }
            Line::Ask(q, site, give) => {
                y += 10.0; let t = layout(q, body, w - 26.0, true, Align::Left); let th = t.size().1; let opts: &[(&str, Approval)] = if *site { &[("Allow", Approval::Once), ("Allow on this site", Approval::Site), ("Don't", Approval::No)] } else { &[("Allow", Approval::Once), ("Don't", Approval::No)] }; let r = Rect::new(PAD, y, w, th + 64.0); ui.pen.outline(r, 12.0, 1.5, p.accent); ui.draw_text(r.x + 13.0, r.y + 11.0, &t, p.text); ui.note(q, Rect::new(r.x + 13.0, r.y + 11.0, w - 26.0, th)); let mut x = r.x + 13.0;
                for (label, a) in opts { let (me, g, a) = (self.clone(), give.clone(), *a); x += ui.text_button(x, r.y + th + 22.0, 30.0, a == Approval::Once, act(format!("answer{label}"), *label, move || { let g1 = g.borrow_mut().take(); if let Some(g) = g1 { g.give(a) } me.log.borrow_mut().retain(|l| !matches!(l, Line::Ask(..))); me.redraw() })) + 7.0 } y += r.h + 2.0
            }
        } } y
    }
    fn save(&self, n: usize) {
        let (f, saved) = match self.log.borrow().get(n) { Some(Line::File(f, s)) => (f.clone(), s.clone()), _ => return }; if let Some(p) = saved { return shell::show_in_folder(&p) }
        match downloads::save_made(&f.name, &f.bytes) { Ok(p) => { if let Some(Line::File(_, s)) = self.log.borrow_mut().get_mut(n) { *s = Some(p) } } Err(e) => { log(format!("Saving file: {e}")); if let Some(w) = self.win.upgrade() { w.toast(&format!("Couldn't save the file: {e}")) } } } self.redraw()
    }
    /// Words from Orb, with just enough formatting for chat: bold, code, links, headings and lists.
    fn draw_words(self: &Rc<Self>, ui: &mut Ui, n: usize, md: &str, x: f32, y: f32, w: f32, f: Font) -> f32 {
        let r = format(md); let t: Text = layout(&r.text, f, w, true, Align::Left); for (a, l) in &r.bold { t.embolden(*a, *l) } for (a, l) in &r.code { t.mono(*a, *l) } let p = ui.p; let links: Vec<(u32, u32, Color)> = r.links.iter().map(|l| (l.0, l.1, p.accent_text)).collect(); ui.pen.rich(x, y, &t, p.text, &links); let h = t.size().1; let (win, plain) = (self.win.clone(), r.text.clone());
        ui.add(El { id: format!("said{n}"), rect: Rect::new(x, y, w, h), role: Role::Text, name: r.text.clone(), right: Some(Rc::new(move || if let Some(w) = win.upgrade() { let s = plain.clone(); menus::at_mouse(w.hwnd(), w.private, vec![menus::item("copy", "Copy", "", move || input::copy(&s))]); })), ..Default::default() });
        for (i, (a, l, url)) in r.links.iter().enumerate() { for (j, b) in t.boxes(*a, *l).into_iter().enumerate() { let (win, u) = (self.win.clone(), url.clone()); let words: String = String::from_utf16_lossy(&r.text.encode_utf16().skip(*a as usize).take(*l as usize).collect::<Vec<_>>()); ui.add(El { rect: Rect::new(x + b.x, y + b.y, b.w, b.h), hand: true, tip: url.clone(), ..act(format!("link{n}.{i}.{j}"), words, move || if let Some(w) = win.upgrade() { w.open_tab(Some(&u), true, None); }) }) } } h
    }
}

/// Text with its formatting pulled out. Places are counted the way Windows counts characters.
#[derive(Default)]
struct Words { text: String, at: u32, bold: Vec<(u32, u32)>, code: Vec<(u32, u32)>, links: Vec<(u32, u32, String)> }
impl Words { fn push(&mut self, s: &str) -> (u32, u32) { let (a, n) = (self.at, s.encode_utf16().count() as u32); self.text += s; self.at += n; (a, n) } }
fn format(md: &str) -> Words {
    let mut o = Words::default();
    for (i, raw) in md.trim().split('\n').enumerate() {
        if i > 0 { o.push("\n"); } let mut l = raw.trim_end(); let start = o.at; let hashes = l.bytes().take_while(|b| *b == b'#').count(); let head = (1..=6).contains(&hashes) && l[hashes..].starts_with(' '); if head { l = l[hashes..].trim_start() } let lead = l.len() - l.trim_start().len(); if let Some(rest) = l[lead..].strip_prefix("- ").or_else(|| l[lead..].strip_prefix("* ")) { o.push(&l[..lead]); o.push("•  "); l = rest.trim_start() }
        while !l.is_empty() {
            let Some(at) = l.find(['*', '`', '[']) else { o.push(l); break }; o.push(&l[..at]); l = &l[at..];
            if let Some(r) = l.strip_prefix("**") && let Some(e) = r.find("**").filter(|e| *e > 0) { let b = o.push(&r[..e]); o.bold.push(b); l = &r[e + 2..]; continue } if let Some(r) = l.strip_prefix('`') && let Some(e) = r.find('`').filter(|e| *e > 0) { let b = o.push(&r[..e]); o.code.push(b); l = &r[e + 1..]; continue }
            if let Some(r) = l.strip_prefix('[') && let Some(m) = r.find("](").filter(|m| *m > 0 && !r[..*m].contains(']')) && let Some(e) = r[m..].find(')') { let u = &r[m + 2..m + e]; if (u.starts_with("https://") || u.starts_with("http://")) && !u.contains(' ') { let (a, n) = o.push(&r[..m]); o.links.push((a, n, u.into())); l = &r[m + e + 1..]; continue } }
            let c = l.chars().next().map_or(1, char::len_utf8); o.push(&l[..c]); l = &l[c..];
        }
        if head { let n = o.at - start; o.bold.push((start, n)) }
    } o
}

/// Passes what Orb says and does to the panel, unless a new chat has been started since.
struct Voice { orb: Weak<Orb>, turn: u32 }
impl Voice { fn add(&self, f: impl FnOnce(&mut Vec<Line>)) { if let Some(o) = self.orb.upgrade() && o.turn.get() == self.turn { { let mut l = o.log.borrow_mut(); l.retain(|x| !matches!(x, Line::Wait)); f(&mut l) } o.redraw() } } }
impl View for Voice {
    fn text(&self, s: &str) { self.add(|l| match l.last_mut() { Some(Line::Said(t)) => *t = s.into(), _ => l.push(Line::Said(s.into())) }) }
    fn step(&self, icon: &'static str, s: String) { self.add(|l| l.push(Line::Step(icon, s))) }
    fn file(&self, f: Made) { self.add(|l| l.push(Line::File(Rc::new(f), None))) }
    fn ask(&self, q: String, site: bool) -> Later<Approval> { let (g, l) = later(); self.add(|x| x.push(Line::Ask(q, site, Rc::new(RefCell::new(Some(g)))))); if let Some(o) = self.orb.upgrade() { o.stick.set(true) } l }
}

#[cfg(test)]
mod tests {
    #[test] fn reads_chat_formatting() {
        let w = super::format("# Big **news**\n- one `x`\n2 * 3 [site](https://a.b/c) [bad](javascript:1) **"); assert_eq!(w.text, "Big news\n•  one x\n2 * 3 site [bad](javascript:1) **"); assert_eq!(w.links.len(), 1); assert_eq!(w.links[0].2, "https://a.b/c"); assert!(w.bold.contains(&(0, 8)) && w.bold.contains(&(4, 4))); assert_eq!(w.code.len(), 1);
    }
}

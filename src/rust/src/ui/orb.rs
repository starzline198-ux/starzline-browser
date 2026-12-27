//! The Orb side panel. Drawn natively, so opening it starts no web process.
use super::gfx::{Align, Font, Rect, Text, font, layout, measure};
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
use std::collections::HashSet;
use std::rc::{Rc, Weak};
use std::time::Instant;
use windows::Win32::Foundation::{HWND, LRESULT};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus, VK_RETURN};
use windows::Win32::UI::WindowsAndMessaging::*;

type Question = Rc<RefCell<Option<Give<Approval>>>>;
enum Line { Hello, Mine(String), Said(String), Step(&'static str, String), Note(String, bool), Wait, File(Rc<Made>, Option<String>), Ask(String, bool, Question, Instant) }
pub struct Orb { /** When the panel was opened. */ born: Cell<Instant>, me: Weak<Orb>, win: Weak<Window>, surface: RefCell<Option<Rc<Surface>>>, edit: RefCell<Option<Rc<Edit>>>, agent: RefCell<Option<Rc<Agent>>>, log: RefCell<Vec<Line>>, scroll: Cell<f32>, stick: Cell<bool>, most: Cell<f32>, running: RefCell<Option<Stop>>, since: Cell<Instant>, turn: Cell<u32>, /// Which groups of steps are unfolded, by the place of their first step.
    open: RefCell<HashSet<usize>>, texts: RefCell<Vec<Block>>, picked: Cell<Option<(Spot, Spot)>>, from: Cell<Option<(f32, f32)>>, area: Cell<Rect> }
/// Text on the panel that can be selected: which line of the chat, where it is, and what it says.
struct Block { line: usize, at: Rect, x: f32, y: f32, t: Text, s: Vec<u16> }
/// A place in the chat: the line, then how far into it.
type Spot = (usize, u32);

const PAD: f32 = 18.0;
fn greeting() -> &'static str { match unsafe { GetLocalTime() }.wHour { 5..=11 => "Good morning", 12..=17 => "Good afternoon", _ => "Good evening" } }
/// "moonshotai/kimi-k3.1-pro" as a person would say it: "Kimi K3.1 Pro".
fn spoken(model: &str) -> String {
    let m = model.rsplit('/').next().unwrap_or(model).split(':').next().unwrap_or(model);
    m.split('-').map(|w| if matches!(w, "glm" | "gpt" | "oss") { w.to_uppercase() } else { let mut c = w.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str()) }).collect::<Vec<_>>().join(" ")
}
impl Orb {
    pub fn new(w: &Rc<Window>) -> Option<Rc<Self>> {
        let o = Rc::new_cyclic(|me| Self { born: Cell::new(Instant::now()), me: me.clone(), win: Rc::downgrade(w), surface: Default::default(), edit: Default::default(), agent: Default::default(), log: Default::default(), scroll: Cell::new(0.0), stick: Cell::new(true), most: Cell::new(0.0), running: Default::default(), since: Cell::new(Instant::now()), turn: Cell::new(0), open: Default::default(), texts: Default::default(), picked: Default::default(), from: Default::default(), area: Default::default() });
        let (me, keys) = (o.me.clone(), o.me.clone()); let s = Surface::new(Some(w.hwnd()), "Orb", WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, Default::default(), (0, 0, 10, 10), w.private, Some(Box::new(move |_, m, k, _| { if m != WM_KEYDOWN || !input::ctrl() || input::alt() { return None } let o = keys.upgrade()?; match k.0 as u8 { b'C' => o.copy_picked().then_some(LRESULT(0)), b'A' => { o.pick_all(); Some(LRESULT(0)) } _ => None } })), move |ui| if let Some(o) = me.upgrade() { o.draw(ui) })?;
        let me = o.me.clone(); *s.wheel.borrow_mut() = Some(Rc::new(move |_, d| if let Some(o) = me.upgrade() { let y = (o.scroll.get() - d * 80.0).clamp(0.0, o.most.get()); o.scroll.set(y); o.stick.set(y >= o.most.get() - 2.0); o.redraw() })); let me = o.me.clone(); s.finger.set(true); *s.grab.borrow_mut() = Some(Rc::new(move |x, y, twice| if let Some(o) = me.upgrade() { o.grab(x, y, twice) })); let me = o.me.clone(); *s.drag.borrow_mut() = Some(Rc::new(move |x, y, done| if let Some(o) = me.upgrade() { o.drag(x, y, done) })); let e = Edit::new(s.hwnd(), "Message Orb", 14.0, true)?; *e.hint.borrow_mut() = "Ask Orb anything".into();
        let me = o.me.clone(); *e.on_change.borrow_mut() = Some(Rc::new(move || if let Some(o) = me.upgrade() { o.redraw() })); let me = o.me.clone(); *e.on_key.borrow_mut() = Some(Rc::new(move |k| { if k == b'C' as u16 && input::ctrl() && let Some(o) = me.upgrade() && o.edit.borrow().as_ref().is_some_and(|e| { let (a, b) = e.selection(); a == b }) { return o.copy_picked() } if k != VK_RETURN.0 || input::shift() || input::ctrl() || input::alt() { return false } if let Some(o) = me.upgrade() && o.running.borrow().is_none() { o.send_typed() } true })); let me = o.win.clone(); *e.on_focus.borrow_mut() = Some(Rc::new(move |on| if on && let Some(w) = me.upgrade() { w.web_focus.set(false) }));
        *o.surface.borrow_mut() = Some(s); *o.edit.borrow_mut() = Some(e); o.reset(); Some(o)
    }
    pub fn surface(&self) -> Rc<Surface> { self.surface.borrow().clone().expect("the panel has been made") }
    pub fn hwnd(&self) -> HWND { self.surface.borrow().as_ref().map(|s| s.hwnd()).unwrap_or_default() }
    pub fn retint(&self) { if let Some(a) = &*self.agent.borrow() { a.retint() } }
    pub fn redraw(&self) { if let Some(s) = &*self.surface.borrow() { s.redraw() } }
    pub fn has_focus(&self) -> bool { let f = unsafe { GetFocus() }; !f.is_invalid() && (f == self.hwnd() || self.edit.borrow().as_ref().is_some_and(|e| e.hwnd() == f)) }
    pub fn focus(&self) { if client::ready() && let Some(e) = &*self.edit.borrow() { e.focus() } }
    pub fn shut(&self) { self.stop(); self.agent.take(); self.edit.take(); let s = self.surface.borrow_mut().take(); if let Some(s) = s { s.close() } client::release_local_model() }
    /// Stops what's running and withdraws any open question.
    fn stop(&self) { if let Some(s) = &*self.running.borrow() { s.stop() } self.log.borrow_mut().retain(|l| !matches!(l, Line::Ask(..))) }
    fn reset(self: &Rc<Self>) { self.stop(); self.running.take(); self.turn.set(self.turn.get() + 1); if let Some(w) = self.win.upgrade() { *self.agent.borrow_mut() = Some(Agent::new(&w, Rc::new(Voice { orb: self.me.clone(), turn: self.turn.get() }))) } *self.log.borrow_mut() = vec![Line::Hello]; self.open.borrow_mut().clear(); self.picked.set(None); self.scroll.set(0.0); self.stick.set(false); self.redraw() }

    fn send_typed(self: &Rc<Self>) { let t = self.edit.borrow().as_ref().map(|e| e.text()).unwrap_or_default(); self.send(t) }
    /// A question about words from a page. Orb is told they're the page's, not the person's.
    pub fn send_about(self: &Rc<Self>, question: &str, words: &str) { if let Some(a) = &*self.agent.borrow() { a.quote(words) } self.send(format!("{question} {}", words.trim())) }
    pub fn send(self: &Rc<Self>, text: String) {
        let text = text.trim().to_string(); if text.is_empty() || self.running.borrow().is_some() || !client::ready() { return } if let Some(e) = &*self.edit.borrow() { e.set("") } let Some(agent) = self.agent.borrow().clone() else { return };
        { let mut l = self.log.borrow_mut(); if matches!(l.first(), Some(Line::Hello)) { l.clear() } l.push(Line::Mine(text.clone())); l.push(Line::Wait) } let stop = Stop::default(); *self.running.borrow_mut() = Some(stop.clone()); self.since.set(Instant::now()); self.stick.set(true); self.picked.set(None); self.redraw(); let (me, turn) = (self.clone(), self.turn.get());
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
            // the message box: what you type on top, what Orb can see and which model answers underneath
            let lines = e.lines().clamp(1, 8) as f32; let high = lines * e.line_height() + 62.0; let b = Rect::new(12.0, ui.h - 32.0 - high, wide - 24.0, high); foot = b.y - 10.0; let typing = e.focused();
            ui.pen.fill(b, 18.0, p.field); ui.pen.outline(b, 18.0, 1.0, if typing { p.text2.fade(0.55) } else { p.line }); let inner = Rect::new(b.x + 16.0, b.y + 14.0, b.w - 32.0, high - 62.0); e.put(inner, ui.scale, p.text, p.field, p.text2); e.show(true);
            let e2 = e.clone(); ui.add(El { id: "message".into(), rect: Rect::new(b.x, b.y, b.w, high - 44.0), role: Role::Edit, name: "Message Orb".into(), focusable: true, edit: Some(e.clone()), text_cursor: true, press: Some(Rc::new(move |_| e2.focus())), ..Default::default() });
            let full = busy || !e.text().trim().is_empty(); let r = Rect::new(b.right() - 41.0, b.bottom() - 41.0, 32.0, 32.0); let me = self.clone(); ui.round_button(r, if busy { "square" } else { "arrow-up" }, if busy { 12.0 } else { 17.0 }, if full { p.accent } else { p.press }, if full { p.on_accent } else { p.text2 }, act("send", if busy { "Stop" } else { "Send" }, move || if me.running.borrow().is_some() { me.stop() } else { me.send_typed(); me.focus() }));
            let small = font(12.0); let row = Rect::new(b.x + 10.0, b.bottom() - 39.0, 0.0, 28.0); let m = spoken(&client::model()); let mw = measure(&m, small).0.min(b.w * 0.42); let mr = Rect { x: r.x - mw - 32.0, w: mw + 26.0, ..row }; let w2 = w.clone(); ui.row(mr, false, El { tip: "Change the AI model".into(), say: format!("AI model: {m}"), focusable: true, ..act("model", "AI model", move || w2.open_settings("assistant")) }); ui.line(&m, Rect { x: mr.x + 7.0, w: mw, ..mr }, small, p.text2); ui.pen.icon("chevron-down", Rect { x: mr.right() - 18.0, w: 12.0, ..mr }, 12.0, p.text2);
            let u = w.active().map(|t| t.address()).unwrap_or_default(); let web = omnibox::is_web_url(&u); let (short, long) = if web { let h = omnibox::host_of(&u); (h.trim_start_matches("www.").to_string(), format!("Can see {h} when you ask about it")) } else { ("No page open".into(), "Open a page to ask about it".into()) }; let room = (mr.x - row.x - 34.0).max(0.0);
            if room > 24.0 { ui.pen.icon(if web { "globe" } else { "app-window" }, Rect { x: row.x + 6.0, w: 14.0, ..row }, 14.0, p.text2); let c = Rect { x: row.x + 26.0, w: room, ..row }; ui.line(&short, c, small, p.text2); ui.add(El { rect: Rect { w: room + 26.0, ..row }, role: Role::Text, name: long.clone(), tip: long, ..Default::default() }) }
            ui.line_mid("Orb can make mistakes. Check anything important.", Rect::new(12.0, ui.h - 27.0, wide - 24.0, 20.0), font(11.0), p.text2);
        } else { e.show(false) }
        top += 2.0; let area = Rect::new(1.0, top, wide - 1.0, (foot - top).max(1.0)); if self.stick.get() { self.scroll.set(self.most.get()) } ui.clip(area); self.area.set(area); self.texts.borrow_mut().clear(); let y0 = top - self.scroll.get(); let end = if ready { self.draw_log(ui, y0, area.h, face) } else { self.draw_setup(ui, y0) }; ui.unclip(); let most = (end - y0 - area.h + 12.0).max(0.0); if (most - self.most.replace(most)).abs() > 0.5 { let me = self.me.clone(); exec::post(move || if let Some(o) = me.upgrade() { o.redraw() }) } if self.scroll.get() > most { self.scroll.set(most) }
        if most > 0.0 { let h = (area.h * area.h / (area.h + most)).max(28.0); ui.pen.fill(Rect::new(wide - 7.0, top + (area.h - h) * self.scroll.get() / most, 4.0, h), 2.0, p.text2.fade(0.35)) }
        let fresh = matches!(self.log.borrow().first(), Some(Line::Hello)) && ready; if !fresh { ui.pen.orb(Rect::new(PAD - 2.0, 11.0, 24.0, 24.0), &p, face) } ui.line("Orb", Rect::new(if fresh { PAD } else { 49.0 }, 0.0, 100.0, 46.0), font(14.0).bold(), p.text); let mut x = wide - 38.0; let mut b = |ui: &mut Ui, icon, name: &'static str, f: Rc<dyn Fn()>| { ui.icon_button(Rect::new(x, 9.0, 30.0, 28.0), icon, if icon == "plus" { 17.0 } else { 15.0 }, if icon == "plus" && fresh { p.text2.fade(0.6) } else { p.text }, El { tip: name.into(), ..act(name, name, move || f()) }); x -= 31.0 };
        let (w1, w2, me) = (w.clone(), w.clone(), self.clone()); b(ui, "x", "Close Orb", Rc::new(move || w1.run("assistant"))); b(ui, "settings", "Assistant settings", Rc::new(move || w2.open_settings("assistant"))); b(ui, "plus", "New chat", Rc::new(move || { me.reset(); me.focus() }));
    }
    fn draw_setup(self: &Rc<Self>, ui: &mut Ui, y0: f32) -> f32 {
        let p = ui.p; let w = ui.w - 2.0 * PAD - 2.0; let mut y = y0 + 20.0; ui.pen.orb(Rect::new(PAD, y, 76.0, 76.0), &p, None); y += 98.0; y += ui.para("Ask about a page, or have things done for you", PAD, y, w, font(17.0).bold(), p.text) + 8.0; y += ui.para("Orb can summarise what you're reading, click and type for you, and turn what's on a page into a file. It checks with you before it changes anything.", PAD, y, w, font(13.0).line(20.0), p.text2) + 16.0;
        let me = self.clone(); ui.text_button(PAD, y, 34.0, true, act("connect", "Connect for free", move || { let me = me.clone(); exec::spawn(async move { let Some(w) = me.win.upgrade() else { return }; let w1 = w.clone(); match client::connect(move |u| { w1.open_tab(Some(u), true, None); }).await { Ok(()) => { me.redraw(); me.focus() } Err(e) if e == STOPPED => {} Err(e) => w.toast(&e) } }) })); y += 42.0;
        let win = self.win.clone(); ui.text_button(PAD, y, 30.0, false, act("other", "Use another provider", move || if let Some(w) = win.upgrade() { w.open_settings("assistant") })); y += 44.0; y += ui.para("Free models come from OpenRouter, which needs a free account. You get about 50 requests a day. What you ask, and the text of pages you ask about, is sent to the company running the model, so don't use it with private pages.", PAD, y, w, font(12.0).line(18.5), p.text2); y
    }

    fn draw_log(self: &Rc<Self>, ui: &mut Ui, y0: f32, tall: f32, face: Option<f32>) -> f32 {
        let p = ui.p; let w = ui.w - 2.0 * PAD - 2.0; let mut y = y0; let body = font(14.0).line(22.5); let log = self.log.borrow(); let busy = face.is_some(); let asked = log.iter().rposition(|l| matches!(l, Line::Mine(_)));
        for (n, l) in log.iter().enumerate() { match l {
            Line::Hello => {
                y += ((tall - 330.0) * 0.42).max(14.0); let t = self.born.get().elapsed().as_secs_f32(); let t = if t < 2.4 && ui.can_move() { ui.again(); Some(t) } else { None }; ui.pen.orb(Rect::new(PAD + (w - 56.0) / 2.0, y, 56.0, 56.0), &p, t); y += 74.0;
                let hi = greeting(); let t = layout(hi, font(25.0), w, true, Align::Center); t.serif(hi.len() as u32); let h = layout(hi, font(25.0), w, true, Align::Center).size().1; ui.draw_text(PAD, y, &t, p.text); ui.note(hi, Rect::new(PAD, y, w, h)); y += h + 6.0; ui.line_mid("What can I help you with?", Rect::new(PAD, y, w, 22.0), font(14.0), p.text2); y += 46.0;
                for (icon, s) in [("file-text", "Summarise this page"), ("table", "Put the items on this page in a spreadsheet"), ("gauge", "Free up memory")] { let me = self.clone(); let r = Rect::new(PAD, y, w, 40.0); ui.pen.outline(r, 12.0, 1.0, p.line); ui.row(r, false, El { focusable: true, ..act(s, s, move || me.send(s.into())) }); ui.pen.icon(icon, Rect::new(r.x + 13.0, r.y, 16.0, r.h), 16.0, p.text2); ui.line(s, Rect::new(r.x + 40.0, r.y, r.w - 50.0, r.h), font(13.0), p.text); y += 47.0 }
            }
            Line::Mine(s) => { let t = layout(s, body, w * 0.86 - 28.0, true, Align::Left); let (tw, th) = t.size(); y += if n == 0 { 10.0 } else { 24.0 }; let r = Rect::new(PAD + w - tw - 28.0, y, tw + 28.0, th + 18.0); ui.pen.fill(r, 16.0, p.field); self.block(ui, n, r, r.x + 14.0, y + 9.0, &t, s); ui.draw_text(r.x + 14.0, y + 9.0, &t, p.text); self.text_el(ui, format!("mine{n}"), s, r); y += r.h + 6.0 }
            Line::Said(s) => { y += 12.0; y += self.draw_words(ui, n, s, PAD, y, w, body); if matches!(log.get(n + 1), None | Some(Line::Mine(_))) && !(busy && n + 1 == log.len()) { y += 6.0; self.draw_after(ui, n, y, Some(format(s).text), asked.filter(|a| *a < n).and_then(|a| if let Line::Mine(q) = &log[a] { Some(q.clone()) } else { None })); y += 28.0 } }
            Line::Step(..) => {
                // a run of steps folds into one line that can be opened
                if n > 0 && matches!(log[n - 1], Line::Step(..)) { continue } let run: Vec<_> = log[n..].iter().map_while(|l| if let Line::Step(i, s) = l { Some((*i, s)) } else { None }).collect(); let live = busy && n + run.len() == log.len(); let (icon, last) = run[run.len() - 1]; let open = self.open.borrow().contains(&n); y += 10.0; let small = font(13.0);
                let head = if live || run.len() == 1 { last.clone() } else { format!("Took {} steps", run.len()) }; let c = if let (true, Some(t)) = (live && ui.can_move(), face) { p.text.fade(0.82 + 0.18 * (t * 3.2).cos()) } else { p.text2 }; let many = run.len() > 1; let r = Rect::new(PAD - 6.0, y, w + 12.0, 30.0);
                if many { let me = self.clone(); ui.row(r, false, El { say: format!("{head}. {}", if open { "Hide steps" } else { "Show steps" }), focusable: true, ..act(format!("steps{n}"), "Steps", move || { { let mut o = me.open.borrow_mut(); if !o.remove(&n) { o.insert(n); } } me.stick.set(false); me.redraw() }) }) } else { ui.note(&head, r) }
                ui.pen.icon(if live || !many { icon } else { "list" }, Rect::new(PAD, y, 15.0, 30.0), 15.0, p.text2); let tw = ui.line(&head, Rect::new(PAD + 24.0, y, w - 46.0, 30.0), small, c); if many { ui.pen.icon(if open { "chevron-down" } else { "chevron-right" }, Rect::new(PAD + 29.0 + tw, y, 13.0, 30.0), 13.0, p.text2) } y += 32.0;
                if many && open { let top = y; for (icon, s) in &run { ui.pen.icon(icon, Rect::new(PAD + 24.0, y + 3.0, 14.0, 19.0), 14.0, p.text2); y += ui.para(s, PAD + 46.0, y + 3.0, w - 46.0, font(12.5).line(19.0), p.text2) + 8.0 } ui.pen.fill(Rect::new(PAD + 7.0, top, 1.0, y - top - 4.0), 0.0, p.line) }
            }
            Line::Note(s, bad) => { y += 12.0; let t = layout(s, body, w, true, Align::Left); let r = Rect::new(PAD, y, w, t.size().1); self.block(ui, n, r, PAD, y, &t, s); ui.draw_text(PAD, y, &t, if *bad { p.danger } else { p.text2 }); self.text_el(ui, format!("note{n}"), s, r); y += r.h; if !busy && n + 1 == log.len() { y += 6.0; self.draw_after(ui, n, y, None, asked.and_then(|a| if let Line::Mine(q) = &log[a] { Some(q.clone()) } else { None })); y += 28.0 } }
            Line::Wait => { y += 12.0; ui.pen.orb(Rect::new(PAD, y, 20.0, 20.0), &p, face); let c = if let (true, Some(t)) = (ui.can_move(), face) { p.text.fade(0.82 + 0.18 * (t * 3.2).cos()) } else { p.text2 }; ui.para("Thinking…", PAD + 29.0, y, w - 29.0, font(14.0), c); y += 24.0 }
            Line::File(f, saved) => {
                y += 10.0; let r = Rect::new(PAD, y, w, 56.0); ui.pen.fill(r, 12.0, p.field); let label = if saved.is_some() { "Show in folder" } else { "Download" }; let bw = button_width(label, true); let me = self.clone(); let name = if saved.is_some() { label.into() } else { format!("Download {}", f.name) }; let br = Rect::new(r.right() - bw - 10.0, r.y + 13.0, bw, 30.0);
                ui.wide_button(br, true, false, El { say: name, ..act(format!("file{n}"), label, move || me.save(n)) }); ui.pen.icon("file", Rect::new(r.x + 13.0, r.y, 20.0, r.h), 20.0, p.accent_text); let t = Rect::new(r.x + 44.0, r.y + 9.0, br.x - r.x - 52.0, 19.0); ui.line(&f.name, t, font(13.0), p.text); ui.note(&f.name, t); let t = Rect { y: r.y + 28.0, h: 18.0, ..t }; ui.line(&f.about, t, font(12.0), p.text2); ui.note(&f.about, t); y += r.h + 2.0
            }
            Line::Ask(q, site, give, since) => {
                y += 10.0; let t = layout(q, body, w - 26.0, true, Align::Left); let th = t.size().1; let opts: &[(&str, Approval)] = if *site { &[("Allow", Approval::Once), ("Allow on this site", Approval::Site), ("Don't", Approval::No)] } else { &[("Allow", Approval::Once), ("Don't", Approval::No)] }; let r = Rect::new(PAD, y, w, th + 64.0); ui.pen.outline(r, 12.0, 1.5, p.accent); ui.draw_text(r.x + 13.0, r.y + 11.0, &t, p.text); ui.note(q, Rect::new(r.x + 13.0, r.y + 11.0, w - 26.0, th)); let mut x = r.x + 13.0;
                for (label, a) in opts { let (me, g, a) = (self.clone(), give.clone(), *a); x += ui.text_button(x, r.y + th + 22.0, 30.0, a == Approval::Once, El { since: Some(*since), ..act(format!("answer{label}"), *label, move || { let g1 = g.borrow_mut().take(); if let Some(g) = g1 { g.give(a) } me.log.borrow_mut().retain(|l| !matches!(l, Line::Ask(..))); me.redraw() }) }) + 7.0 } y += r.h + 2.0
            }
        } } y
    }
    /// The small buttons under a finished reply.
    fn draw_after(self: &Rc<Self>, ui: &mut Ui, n: usize, y: f32, copy: Option<String>, again: Option<String>) {
        let p = ui.p; let mut x = PAD - 6.0; if let Some(s) = copy { let win = self.win.clone(); ui.icon_button(Rect::new(x, y, 28.0, 26.0), "copy", 14.0, p.text2, El { tip: "Copy".into(), ..act(format!("copy{n}"), "Copy reply", move || { input::copy(&s); if let Some(w) = win.upgrade() { w.toast("Copied.") } }) }); x += 30.0 }
        if let Some(q) = again && self.running.borrow().is_none() && self.log.borrow().len() == n + 1 { let me = self.clone(); ui.icon_button(Rect::new(x, y, 28.0, 26.0), "rotate-cw", 14.0, p.text2, El { tip: "Ask again".into(), ..act(format!("again{n}"), "Ask again", move || me.send(q.clone())) }) }
    }
    // ---------- selecting text ----------

    /// Remembers a piece of text so it can be selected, and draws the selected part's background.
    fn block(&self, ui: &mut Ui, line: usize, at: Rect, x: f32, y: f32, t: &Text, s: &str) {
        let s: Vec<u16> = s.encode_utf16().collect(); if let Some((a, b)) = self.picked_in(line, s.len() as u32) { for r in t.boxes(a, b - a) { ui.pen.fill(Rect::new(x + r.x, y + r.y, r.w.max(3.0), r.h), 2.0, ui.p.accent.fade(0.34)) } } self.texts.borrow_mut().push(Block { line, at, x, y, t: t.again(), s });
    }
    fn text_el(&self, ui: &mut Ui, id: String, s: &str, r: Rect) {
        let (win, me, plain) = (self.win.clone(), self.me.clone(), s.to_string()); ui.add(El { id, rect: r, role: Role::Text, name: s.into(), text_cursor: true, right: Some(Rc::new(move || if let Some(w) = win.upgrade() { let (me, s) = (me.clone(), plain.clone()); menus::at_mouse(w.hwnd(), w.private, vec![menus::item("copy", "Copy", "Ctrl+C", move || if !me.upgrade().is_some_and(|o| o.copy_picked()) { input::copy(&s) })]); })), ..Default::default() })
    }
    /// The selection, start first.
    fn range(&self) -> Option<(Spot, Spot)> { self.picked.get().filter(|(a, b)| a != b).map(|(a, b)| if a <= b { (a, b) } else { (b, a) }) }
    fn picked_in(&self, line: usize, len: u32) -> Option<(u32, u32)> { let (a, b) = self.range()?; if line < a.0 || line > b.0 { return None } let from = if line == a.0 { a.1.min(len) } else { 0 }; let to = if line == b.0 { b.1.min(len) } else { len }; (to > from).then_some((from, to)) }
    fn picked_text(&self) -> String { self.texts.borrow().iter().filter_map(|b| self.picked_in(b.line, b.s.len() as u32).map(|(x, y)| String::from_utf16_lossy(&b.s[x as usize..y as usize]))).collect::<Vec<_>>().join("\n\n") }
    fn copy_picked(&self) -> bool { let s = self.picked_text(); if s.is_empty() { return false } input::copy(&s); true }
    fn pick_all(&self) { let l = self.texts.borrow(); if let (Some(a), Some(b)) = (l.first(), l.last()) { self.picked.set(Some(((a.line, 0), (b.line, b.s.len() as u32)))) } drop(l); self.redraw() }
    /// The place nearest a point, even outside the text.
    fn spot(&self, x: f32, y: f32) -> Option<Spot> { let l = self.texts.borrow(); let b = l.iter().find(|b| y < b.at.bottom()).or(l.last())?; Some((b.line, if y < b.at.y { 0 } else if y >= b.at.bottom() { b.s.len() as u32 } else { b.t.place(x - b.x, y - b.y).min(b.s.len() as u32) })) }
    fn grab(&self, x: f32, y: f32, twice: bool) {
        self.from.set(None); let s = self.surface(); if !self.area.get().has(x, y) || s.hit(x, y).is_some_and(|e| e.click.is_some()) { return } self.picked.set(None); let on = self.texts.borrow().iter().any(|b| b.at.has(x, y)); if let (true, Some(at)) = (on, self.spot(x, y)) {
            self.from.set(Some((x, y))); self.picked.set(Some((at, at))); let _ = unsafe { SetFocus(Some(s.hwnd())) };
            if twice && let Some(b) = self.texts.borrow().iter().find(|b| b.line == at.0) { let word = |i: usize| char::from_u32(b.s[i] as u32).is_none_or(|c| c.is_alphanumeric() || c == '_'); let (mut i, mut j) = (at.1 as usize, at.1 as usize); while i > 0 && word(i - 1) { i -= 1 } while j < b.s.len() && word(j) { j += 1 } self.picked.set(Some(((at.0, i as u32), (at.0, j as u32)))) }
        } self.redraw()
    }
    fn drag(&self, x: f32, y: f32, done: bool) {
        let Some((a, b)) = self.from.get() else { return }; if !done && (x - a).abs() + (y - b).abs() > 3.0 { let r = self.area.get(); let push = if y < r.y { y - r.y } else if y > r.bottom() { y - r.bottom() } else { 0.0 }; if push != 0.0 { self.stick.set(false); self.scroll.set((self.scroll.get() + push.clamp(-24.0, 24.0)).clamp(0.0, self.most.get())) } if let (Some(at), Some((start, _))) = (self.spot(x, y), self.picked.get()) { self.picked.set(Some((start, at))); self.redraw() } }
        if done { self.from.set(None) }
    }
    fn save(&self, n: usize) {
        let (f, saved) = match self.log.borrow().get(n) { Some(Line::File(f, s)) => (f.clone(), s.clone()), _ => return }; if let Some(p) = saved { return shell::show_in_folder(&p) }
        match downloads::save_made(&f.name, &f.bytes) { Ok(p) => { if let Some(Line::File(_, s)) = self.log.borrow_mut().get_mut(n) { *s = Some(p) } } Err(e) => { log(format!("Saving file: {e}")); if let Some(w) = self.win.upgrade() { w.toast(&format!("Couldn't save the file: {e}")) } } } self.redraw()
    }
    /// Words from Orb, with just enough formatting for chat: bold, code, links, headings and lists.
    /// The model writes these links, and a page may have told it what to put in them, so one it made up is shown in full first.
    fn open_link(self: &Rc<Self>, win: &std::rc::Weak<Window>, u: &str) { let Some(w) = win.upgrade() else { return }; let known = self.agent.borrow().as_ref().is_some_and(|a| a.knows(u)); if known || shell::sure(&format!("Orb wrote this address itself. Open it?\n\n{u}")) { w.open_tab(Some(u), true, None); } }
    fn draw_words(self: &Rc<Self>, ui: &mut Ui, n: usize, md: &str, x: f32, y: f32, w: f32, f: Font) -> f32 {
        let r = format(md); let t: Text = layout(&r.text, f, w, true, Align::Left); for (a, l) in &r.bold { t.embolden(*a, *l) } for (a, l) in &r.code { t.mono(*a, *l) } let p = ui.p; let links: Vec<(u32, u32, Color)> = r.links.iter().map(|l| (l.0, l.1, p.accent_text)).collect(); let h = t.size().1; self.block(ui, n, Rect::new(x, y, w, h), x, y, &t, &r.text); ui.pen.rich(x, y, &t, p.text, &links); self.text_el(ui, format!("said{n}"), &r.text, Rect::new(x, y, w, h));
        for (i, (a, l, url)) in r.links.iter().enumerate() { for (j, b) in t.boxes(*a, *l).into_iter().enumerate() { let (me, win, u) = (self.clone(), self.win.clone(), url.clone()); let words: String = String::from_utf16_lossy(&r.text.encode_utf16().skip(*a as usize).take(*l as usize).collect::<Vec<_>>()); ui.add(El { rect: Rect::new(x + b.x, y + b.y, b.w, b.h), hand: true, tip: url.clone(), ..act(format!("link{n}.{i}.{j}"), words, move || me.open_link(&win, &u)) }) } } h
    }
}

/// Text with its formatting pulled out. Places are counted the way Windows counts characters.
#[derive(Default)]
struct Words { text: String, at: u32, bold: Vec<(u32, u32)>, code: Vec<(u32, u32)>, links: Vec<(u32, u32, String)> }
impl Words { fn push(&mut self, s: &str) -> (u32, u32) { let (a, n) = (self.at, s.encode_utf16().count() as u32); self.text += s; self.at += n; (a, n) } }
/// The panel is too narrow for tables, so each row becomes a line: the first cell, then the others with their headings.
fn untable(md: &str) -> String {
    let cells = |l: &str| -> Vec<String> { l.trim().trim_matches('|').split('|').map(|c| c.trim().to_string()).collect() }; let rule = |l: &str| l.contains('-') && l.contains('|') && l.chars().all(|c| "|-: ".contains(c)); let lines: Vec<&str> = md.lines().collect(); let mut out: Vec<String> = vec![]; let mut i = 0;
    while i < lines.len() {
        if lines[i].trim().starts_with('|') && lines.get(i + 1).is_some_and(|l| rule(l.trim())) { let head = cells(lines[i]); i += 2; while i < lines.len() && lines[i].trim().starts_with('|') { let c = cells(lines[i]); let rest: Vec<String> = c.iter().enumerate().skip(1).filter(|(_, v)| !v.is_empty()).map(|(k, v)| match head.get(k) { Some(h) if head.len() > 2 && !h.is_empty() => format!("{} {v}", h.replace("**", "").to_lowercase()), _ => v.clone() }).collect(); let first = c[0].replace("**", ""); out.push(if rest.is_empty() { format!("- {first}") } else if first.is_empty() { format!("- {}", rest.join(", ")) } else { format!("- **{first}**: {}", rest.join(", ")) }); i += 1 } continue }
        // no gap between a heading and what it's about
        let heading = |l: &String| { let l = l.trim(); l.starts_with('#') || l.len() > 4 && l.starts_with("**") && l.ends_with("**") && l.matches("**").count() == 2 }; let l = lines[i].trim();
        if !matches!(l, "---" | "***" | "___") && !(l.is_empty() && out.last().is_some_and(heading)) { out.push(lines[i].into()) } i += 1
    } out.join("\n")
}
fn format(md: &str) -> Words {
    let md = &untable(md); let mut o = Words::default();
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
    fn ask(&self, q: String, site: bool) -> Later<Approval> { let (g, l) = later(); self.add(|x| x.push(Line::Ask(q, site, Rc::new(RefCell::new(Some(g))), Instant::now()))); if let Some(o) = self.orb.upgrade() { o.stick.set(true) } l }
}

#[cfg(test)]
mod tests {
    #[test] fn reads_chat_formatting() {
        let w = super::format("# Big **news**\n- one `x`\n2 * 3 [site](https://a.b/c) [bad](javascript:1) **"); assert_eq!(w.text, "Big news\n•  one x\n2 * 3 site [bad](javascript:1) **"); assert_eq!(w.links.len(), 1); assert_eq!(w.links[0].2, "https://a.b/c"); assert!(w.bold.contains(&(0, 8)) && w.bold.contains(&(4, 4))); assert_eq!(w.code.len(), 1);
    }
    #[test] fn turns_tables_into_lines() {
        assert_eq!(super::format("**Front**\n\n| Metric | Value | Score |\n|---|:-:|---|\n| **Jaw angle** | 121.4° | 8.2 |\n| Tilt | | 7 |\n---\nDone | ok").text, "Front\n•  Jaw angle: value 121.4°, score 8.2\n•  Tilt: score 7\nDone | ok");
    }
    #[test] fn says_model_names_plainly() { for (a, b) in [("z-ai/glm-5.3:free", "GLM 5.3"), ("moonshotai/kimi-k3.1-pro", "Kimi K3.1 Pro"), ("gemini-helium", "Gemini Helium"), ("auto", "Auto")] { assert_eq!(super::spoken(a), b) } }
}

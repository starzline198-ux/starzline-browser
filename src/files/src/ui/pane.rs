//! The folder itself, as a list or as pictures, and the start page.
use super::gfx::{Align, Rect, font, layout, measure};
use super::input;
use super::menus;
use super::side::place_menu;
use super::surface::{El, Role, Ui, act};
use super::tab::{Place, Tab};
use super::window::{Hold, Window};
use crate::core::{self, settings};
use crate::list::{self, Entry};
use crate::{clip, icons, places};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

/// Where everything is, for turning a point into a file and back.
#[derive(Clone, Copy, Default)]
pub struct Shape { pub body: Rect, pub cols: usize, pub cell: (f32, f32), pub tall: f32, pub count: usize }
const HEAD: f32 = 32.0; const ROW: f32 = 32.0; const PAD: f32 = 10.0;
impl Shape {
    /// The box of the nth thing, measured from the top of the list.
    pub fn at(&self, n: usize) -> Rect { let c = self.cols.max(1); Rect::new(PAD + (n % c) as f32 * self.cell.0, 6.0 + (n / c) as f32 * self.cell.1, self.cell.0, self.cell.1) }
    pub fn most(&self) -> f32 { (self.tall - self.body.h).max(0.0) }
    /// Everything touching a box.
    pub fn touching(&self, r: Rect) -> Vec<usize> { if self.cell.1 <= 0.0 { return vec![] } let c = self.cols.max(1); let from = ((r.y - 6.0) / self.cell.1).floor().max(0.0) as usize * c; let to = ((((r.bottom() - 6.0) / self.cell.1).floor().max(-1.0) + 1.0) as usize * c).min(self.count); (from..to).filter(|n| { let b = self.at(*n).inset(3.0); b.x < r.right() && b.right() > r.x && b.y < r.bottom() && b.bottom() > r.y }).collect() }
}

pub fn draw(ui: &mut Ui, w: &Rc<Window>, r: Rect) {
    let Some(t) = w.active() else { return }; let p = ui.p; ui.pen.fill(r, 0.0, p.surface); if t.place() == Place::Home && !t.searching() { return home(ui, w, &t, r) } if let Some(f) = t.folder() { w.takes_drops(r, f) }
    let grid = settings::cur().view == "grid"; let head = if grid { 0.0 } else { HEAD }; let body = Rect::new(r.x, r.y + head, r.w, r.h - head); let n = t.count(); let room = r.w - 2.0 * PAD - 8.0;
    let s = if grid { let cols = ((room / 128.0).floor() as usize).max(1); Shape { body, cols, cell: (room / cols as f32, 146.0), tall: n.div_ceil(cols) as f32 * 146.0 + 40.0, count: n } } else { Shape { body, cols: 1, cell: (room, ROW), tall: n as f32 * ROW + 40.0, count: n } }; w.shape.set(s);
    // the empty space behind the files: a press there starts a box to pick with
    let (a, b) = (w.clone(), w.clone()); ui.add(El { id: "space".into(), rect: body, role: Role::Text, name: format!("{} in {}", core::items(n), t.place().name()), press: Some(Rc::new(move |_| a.press_space())), right: Some(Rc::new(move || b.space_menu())), ..Default::default() });
    if let Some(n) = t.reveal.take().filter(|i| *i < n) { let b = s.at(n); let y = t.scroll.get(); t.scroll.set(if b.y < y + 6.0 { b.y - 6.0 } else if b.bottom() > y + body.h - 6.0 { b.bottom() - body.h + 6.0 } else { y }) }
    t.scroll.set(t.scroll.get().clamp(0.0, s.most())); let key = format!("scroll{}", t.id); if t.jump.take() { ui.jump(&key, t.scroll.get()) } let y0 = ui.glide(&key, t.scroll.get(), 170.0); w.seen_scroll.set(y0);
    let wrong = t.wrong.borrow().clone(); if let Some(e) = wrong { return says(ui, w, body, "circle-alert", "This folder can't be shown", &e, true) }
    if n == 0 { if t.looking.get() { return says(ui, w, body, "search", "Looking", "", false) } if let Some(b) = t.busy.get() { if b.elapsed().as_millis() > 200 { says(ui, w, body, "folder-open", "Opening", "", false) } return } let (i, a, b) = if t.searching() { ("search", "Nothing found", "Try fewer words, or part of the name.") } else { ("folder-open", "This folder is empty", "Drop files here, or right-click to make something new.") }; return says(ui, w, body, i, a, b, false) }
    // a different folder settles into place; the same one just changes
    let keep = format!("in{}.{}", t.id, t.visit.get()); let k = ui.glide_from(&keep, 0.0, 1.0, 200.0); ui.forget(|x| !x.starts_with("in") || x == keep); let slide = (1.0 - k) * 10.0;
    ui.clip(body); let cut = clip::cut(); let c = s.cols; let first = ((y0 - 6.0) / s.cell.1).floor().max(0.0) as usize * c; let last = (((y0 + body.h) / s.cell.1).ceil() as usize * c).min(n); let cols = columns(r.w, t.searching());
    for i in first..last {
        let Some(e) = t.entry(i) else { break }; let b = s.at(i); let b = Rect::new(body.x + b.x, body.y + b.y - y0 + slide, b.w, b.h); let dim = if cut.contains(&e.path) { 0.45 } else if e.hidden() { 0.6 } else { 1.0 } * k;
        if e.dir { let (top, end) = (b.y.max(body.y), b.bottom().min(body.bottom())); if end > top { w.takes_drops(Rect::new(b.x, top, b.w, end - top), e.path.clone()) } } if grid { tile(ui, w, &t, i, &e, b, dim) } else { line(ui, w, &t, i, &e, b, dim, &cols) }
    }
    if let Some(b) = w.band.get() { let b = Rect::new(body.x + b.x, body.y + b.y - y0, b.w, b.h); ui.pen.fill(b, 3.0, p.accent.fade(0.16)); ui.pen.outline(b, 3.0, 1.0, p.accent.fade(0.8)) }
    ui.unclip(); bar(ui, w, &s, y0); if !grid { header(ui, w, Rect::new(r.x, r.y, r.w, HEAD), &cols) }
}

/// A picture and a few words in the middle, for when there's nothing to list.
fn says(ui: &mut Ui, w: &Rc<Window>, r: Rect, icon: &'static str, title: &str, text: &str, retry: bool) {
    let p = ui.p; let y = r.y + (r.h * 0.36 - 40.0).max(10.0); let x = r.x + 20.0; let wide = r.w - 40.0; ui.pen.icon(icon, Rect::new(x, y, wide, 34.0), 34.0, p.text2); let a = Rect::new(x, y + 48.0, wide, 26.0); ui.line_mid(title, a, font(16.0).bold(), p.text); ui.note(title, a);
    if !text.is_empty() { let tw = wide.min(420.0); let t = layout(text, font(13.0).line(20.0), tw, true, Align::Center); ui.draw_text(x + (wide - tw) / 2.0, y + 78.0, &t, p.text2); ui.note(text, Rect::new(x, y + 78.0, wide, 40.0)) } if retry { let me = w.clone(); ui.text_button(x + wide / 2.0 - 42.0, y + 128.0, 30.0, true, act("retry", "Try again", move || me.reload())); }
}

struct Column { key: &'static str, name: &'static str, x: f32, w: f32 }
/// Which columns fit, from the right edge inwards. Names always do, and come first.
fn columns(wide: f32, searching: bool) -> Vec<Column> {
    let mut l = vec![]; let mut right = wide - PAD - 18.0; let mut add = |key, name, w: f32| { right -= w + 6.0; l.push(Column { key, name, x: right, w }) }; if wide > 380.0 { add("size", "Size", 84.0) } if searching && wide > 640.0 { add("", "Folder", 220.0) } if !searching && wide > 700.0 { add("kind", "Kind", 164.0) } if wide > 520.0 { add("time", "Changed", 142.0) }
    l.push(Column { key: "name", name: "Name", x: PAD + 44.0, w: right - PAD - 56.0 }); l.reverse(); l
}
fn header(ui: &mut Ui, w: &Rc<Window>, r: Rect, cols: &[Column]) {
    let p = ui.p; ui.pen.fill(r, 0.0, p.surface); ui.pen.fill(Rect::new(r.x + PAD, r.bottom() - 1.0, r.w - 2.0 * PAD, 1.0), 0.0, p.line.fade(0.7)); let (sort, down) = { let s = settings::cur(); (s.sort.clone(), s.down) };
    for c in cols {
        let b = Rect::new(r.x + c.x - 8.0, r.y + 3.0, c.w, r.h - 7.0); let on = sort == c.key; let id = format!("head{}", c.name); let k = ui.lit(&id, !c.key.is_empty()); if k > 0.0 { ui.pen.fill(b, 6.0, p.hover.fade(k)) } let wide = ui.line(c.name, Rect::new(b.x + 8.0, b.y, b.w - 26.0, b.h), font(12.0), if on { p.text } else { p.text2 });
        if on { ui.pen.icon(if down { "chevron-down" } else { "chevron-up" }, Rect::new(b.x + 12.0 + wide, b.y, 12.0, b.h), 12.0, p.accent_text) } if !c.key.is_empty() { let (me, key) = (w.clone(), c.key); ui.add(El { rect: b, say: format!("Sort by {}", c.name.to_lowercase()), ..act(id, c.name, move || me.sort_by(key)) }) }
    }
}

thread_local! { static KINDS: RefCell<HashMap<String, String>> = RefCell::default(); static SHORT: RefCell<HashMap<(String, u32), String>> = RefCell::default(); }
/// "PNG file", the way Windows says it.
fn kind(e: &Entry) -> String {
    use windows::Win32::{Storage::FileSystem::FILE_ATTRIBUTE_NORMAL, UI::Shell::*}; if e.dir { return "Folder".into() } let end = e.ending(); if let Some(k) = KINDS.with(|k| k.borrow().get(&end).cloned()) { return k }
    let mut i = SHFILEINFOW::default(); unsafe { SHGetFileInfoW(&windows::core::HSTRING::from(format!("x.{end}")), FILE_ATTRIBUTE_NORMAL, Some(&mut i), size_of::<SHFILEINFOW>() as u32, SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES); } let n = i.szTypeName.iter().position(|c| *c == 0).unwrap_or(80); let s = String::from_utf16_lossy(&i.szTypeName[..n]); let s = if s.is_empty() || end.is_empty() { "File".into() } else { s }; KINDS.with(|k| k.borrow_mut().insert(end, s.clone())); s
}
/// Shortens a name to two lines, keeping its end, where the number and the kind of file are.
fn two_lines(s: &str, wide: f32) -> String {
    let key = (s.to_string(), wide as u32); if let Some(v) = SHORT.with(|c| c.borrow().get(&key).cloned()) { return v } let fits = |s: &str| layout(s, font(12.5).line(17.0), wide, true, Align::Center).size().1 <= 35.0;
    let v = if fits(s) { s.to_string() } else { let c: Vec<char> = s.chars().collect(); let keep = c.len().saturating_sub(8); let end: String = c[keep..].iter().collect(); let make = |n: usize| format!("{}\u{2026}{end}", c[..n].iter().collect::<String>().trim_end()); let (mut a, mut b) = (0, keep.min(120)); while a < b { let m = (a + b).div_ceil(2); if fits(&make(m)) { a = m } else { b = m - 1 } } make(a) };
    SHORT.with(|c| { let mut c = c.borrow_mut(); if c.len() > 3000 { c.clear() } c.insert(key, v.clone()) }); v
}

/// The control for one file, and its background. `words` is where a press means the file itself rather than the space beside it.
fn control(ui: &mut Ui, w: &Rc<Window>, t: &Rc<Tab>, n: usize, e: &Entry, plate: Rect, words: Rect) {
    let p = ui.p; let id = format!("file{n}"); let on = t.is_picked(n); let hot = ui.lit(&id, true); if on { ui.pen.fill(plate, 8.0, p.accent.fade(if p.dark { 0.2 } else { 0.24 })) } if hot > 0.0 { ui.pen.fill(plate, 8.0, p.hover.fade(if on { 0.5 } else { 0.8 } * hot)) } if t.cursor.get() == Some(n) && w.by_keys.get() { ui.pen.outline(plate, 8.0, 1.5, p.accent.fade(0.9)) }
    let (a, b, c, d, m) = (w.clone(), w.clone(), w.clone(), w.clone(), w.clone()); ui.add(El { id, rect: plate, arrow: true, role: Role::Item, name: e.name.clone(), status: if on { "Picked" } else { "" }, selected: on, press: Some(Rc::new(move |_| a.press_file(n, words))), click: Some(Rc::new(move || b.release_file(n))), double: Some(Rc::new(move || c.open_nth(n, false))), middle: Some(Rc::new(move || m.open_nth(n, true))), right: Some(Rc::new(move || d.file_menu(n))), ..Default::default() })
}
/// The box for a new name, if this is the file being renamed.
fn rename_box(ui: &mut Ui, w: &Rc<Window>, e: &Entry, r: Rect) -> bool {
    let Some((path, b)) = w.renaming.borrow().clone() else { return false }; if path != e.path { return false } let body = w.shape.get().body; if r.y < body.y - 2.0 || r.bottom() > body.bottom() { b.show(false); return true } input::boxed(ui, &b, "rename", "New name", r); true
}
#[allow(clippy::too_many_arguments)]
fn line(ui: &mut Ui, w: &Rc<Window>, t: &Rc<Tab>, n: usize, e: &Entry, r: Rect, dim: f32, cols: &[Column]) {
    let p = ui.p; let left = r.x - PAD; let endings = settings::cur().endings; let name = e.shown(endings); let nc = &cols[0]; let nr = Rect::new(left + nc.x, r.y, nc.w, r.h); let wide = measure(name, font(13.0)).0.min(nr.w); control(ui, w, t, n, e, Rect::new(r.x, r.y + 1.0, r.w, r.h - 2.0), Rect::new(r.x, r.y, nr.x - r.x + wide + 6.0, r.h));
    if let Some(i) = icons::icon(e, 48) { ui.pen.picture(&i, Rect::new(r.x + 12.0, r.y, 20.0, r.h).center(20.0, 20.0), dim) } if !rename_box(ui, w, e, Rect::new(nr.x - 11.0, r.y + 1.0, nr.w.min(360.0), r.h - 2.0)) { ui.line(name, nr, font(13.0), p.text.fade(dim)); }
    for c in &cols[1..] {
        let s = match c.name { "Size" => if e.dir { continue } else { core::size(e.size) }, "Changed" => list::when(e.time), "Kind" => kind(e), _ => { let d = e.path.parent().unwrap_or(&e.path); match t.folder().as_ref().and_then(|f| d.strip_prefix(f).ok()) { Some(x) if !x.as_os_str().is_empty() => x.to_string_lossy().into_owned(), Some(_) => String::new(), None => d.to_string_lossy().into_owned() } } };
        ui.line(&s, Rect::new(left + c.x, r.y, c.w - 12.0, r.h), font(12.0), p.text2.fade(dim));
    }
}
fn tile(ui: &mut Ui, w: &Rc<Window>, t: &Rc<Tab>, n: usize, e: &Entry, r: Rect, dim: f32) {
    let p = ui.p; let plate = r.inset(3.0); control(ui, w, t, n, e, plate, plate); let area = Rect::new(plate.x + 8.0, plate.y + 8.0, plate.w - 16.0, 84.0); let need = (100.0 * ui.scale).round() as i32;
    let pic = icons::preview(e, need); let seen = pic.is_some(); if let Some(i) = pic.or_else(|| icons::icon(e, 192)) { let (iw, ih) = (i.w as f32, i.h as f32); let (rw, rh) = if seen { (area.w, area.h) } else { (64.0, 64.0) }; let k = (rw / iw).min(rh / ih).min(if seen { 1.0 } else { 10.0 }); ui.pen.picture(&i, area.center(iw * k, ih * k), dim) }
    if rename_box(ui, w, e, Rect::new(plate.x + 2.0, plate.y + 96.0, plate.w - 4.0, 30.0)) { return } let endings = settings::cur().endings; let wide = plate.w - 12.0; let s = two_lines(e.shown(endings), wide); let l = layout(&s, font(12.5).line(17.0), wide, true, Align::Center); ui.draw_text(plate.x + 6.0, plate.y + 98.0, &l, p.text.fade(dim))
}

/// The scroll bar: thin until the pointer is near it.
fn bar(ui: &mut Ui, w: &Rc<Window>, s: &Shape, y: f32) {
    if s.most() <= 0.0 { return } let b = s.body; let track = Rect::new(b.right() - 14.0, b.y + 2.0, 14.0, b.h - 4.0); let tall = (track.h * b.h / s.tall).max(34.0); let at = track.y + (track.h - tall) * (y / s.most()).clamp(0.0, 1.0); let held = matches!(*w.hold.borrow(), Some(Hold::Bar { .. })); let k = ui.lit("scrollbar", true).max(if held { 1.0 } else { 0.0 }); let wide = 4.0 + 4.0 * k; ui.pen.fill(Rect::new(track.right() - 3.0 - wide, at, wide, tall), wide / 2.0, ui.p.text2.fade(0.4 + 0.3 * k));
    let me = w.clone(); ui.add(El { id: "scrollbar".into(), rect: track, name: "Scroll".into(), press: Some(Rc::new(move |_| me.press_bar(track, at, tall))), ..Default::default() })
}

fn home(ui: &mut Ui, w: &Rc<Window>, t: &Rc<Tab>, r: Rect) {
    let p = ui.p; let x = r.x + 28.0; let wide = r.w - 56.0; let (known, drives) = (places::known(), places::drives()); let fit = |least: f32| { let c = ((wide + 12.0) / (least + 12.0)).floor().max(1.0); (c, (wide + 12.0) / c - 12.0) }; let ((c, cw), (c2, dw)) = (fit(170.0), fit(260.0)); let rows = |n: usize, c: f32| (n as f32 / c).ceil();
    let s = Shape { body: r, tall: 62.0 + rows(known.len(), c) * 70.0 + 58.0 + rows(drives.len(), c2) * 94.0 + 20.0, ..Default::default() }; w.shape.set(s); t.scroll.set(t.scroll.get().clamp(0.0, s.most())); let key = format!("scroll{}", t.id); if t.jump.take() { ui.jump(&key, t.scroll.get()) } let y0 = ui.glide(&key, t.scroll.get(), 170.0); w.seen_scroll.set(y0);
    let head = |ui: &mut Ui, y: f32, s: &str| { let b = Rect::new(x, y, wide, 26.0); ui.line(s, b, font(15.0).bold(), p.text); ui.note(s, b) };
    let card = |ui: &mut Ui, b: Rect, id: String, name: &str, path: &PathBuf| { let k = ui.lit(&id, true); ui.pen.fill(b, 12.0, Window::side_colour(&p)); if k > 0.0 { ui.pen.fill(b, 12.0, p.hover.fade(k)) } if ui.is_down(&id) { ui.pen.fill(b, 12.0, p.hover) } w.takes_drops(b, path.clone()); let to = Place::Folder(path.clone()); let (a, m, g) = ((w.clone(), to.clone()), (w.clone(), to.clone()), (w.clone(), to)); ui.add(El { rect: b, middle: Some(Rc::new(move || { m.0.open_tab(m.1.clone(), false); })), right: Some(Rc::new(move || { menus::at_mouse(g.0.hwnd(), false, place_menu(&g.0, &g.1)); })), ..act(id, name, move || a.0.go(a.1.clone())) }) };
    let picture = |ui: &mut Ui, path: &PathBuf, icon, b: Rect, size: f32| match icons::place(path, 192) { Some(i) => ui.pen.picture(&i, b.center(size, size), 1.0), None => ui.pen.icon(icon, b, size * 0.75, p.text2) };
    ui.clip(r); let mut y = r.y + 24.0 - y0; head(ui, y, "Folders"); y += 38.0;
    for (i, k) in known.iter().enumerate() { let i = i as f32; let b = Rect::new(x + (i % c) * (cw + 12.0), y + (i / c).floor() * 70.0, cw, 58.0); card(ui, b, format!("home:{}", k.name), k.name, &k.path); picture(ui, &k.path, k.icon, Rect::new(b.x + 14.0, b.y, 30.0, b.h), 30.0); ui.line(k.name, Rect::new(b.x + 56.0, b.y, b.w - 64.0, b.h), font(13.5), p.text); }
    y += rows(known.len(), c) * 70.0 + 20.0; head(ui, y, "Drives"); y += 38.0;
    for (i, d) in drives.iter().enumerate() {
        let i = i as f32; let b = Rect::new(x + (i % c2) * (dw + 12.0), y + (i / c2).floor() * 94.0, dw, 82.0); card(ui, b, format!("home:{}", d.path.display()), &d.name, &d.path); picture(ui, &d.path, "hard-drive", Rect::new(b.x + 14.0, b.y, 34.0, b.h), 34.0); let tx = b.x + 62.0; let tw = b.w - 78.0; ui.line(&d.name, Rect::new(tx, b.y + 12.0, tw, 20.0), font(13.5), p.text); if d.total == 0 { continue }
        let used = 1.0 - d.free as f32 / d.total as f32; let v = ui.glide_from(&format!("used{}", d.path.display()), 0.0, used, 500.0); let line = Rect::new(tx, b.y + 38.0, tw, 6.0); ui.pen.fill(line, 3.0, p.press); ui.pen.fill(Rect::new(line.x, line.y, (line.w * v).max(6.0), 6.0), 3.0, if used > 0.92 { p.danger } else { p.accent });
        let s = format!("{} free of {}", core::size(d.free), core::size(d.total)); let sr = Rect::new(tx, b.y + 50.0, tw, 20.0); ui.line(&s, sr, font(12.0), p.text2); ui.note(&s, sr)
    } ui.unclip(); bar(ui, w, &s, y0)
}

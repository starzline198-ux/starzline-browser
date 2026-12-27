//! The list of places down the left side.
use super::gfx::{Rect, font};
use super::menus;
use super::surface::{El, Role, Ui, act};
use super::tab::{Place, folder_name};
use super::window::Window;
use crate::core::settings;
use crate::list::same;
use crate::{icons, places, shell};
use std::path::PathBuf;
use std::rc::Rc;

const ROW: f32 = 32.0;
pub fn draw(ui: &mut Ui, w: &Rc<Window>, r: Rect) {
    let p = ui.p; ui.pen.fill(r, 0.0, Window::side_colour(&p)); let place = w.active().map(|t| t.place()); let here = place.as_ref().and_then(Place::folder); let home = place == Some(Place::Home); ui.clip(r); let mut y = r.y + 10.0 - w.side_scroll.get(); let top = y;
    // the closest listed place that holds the folder on screen is the one lit
    let (known, drives, pins) = (places::known(), places::drives(), settings::cur().pins.clone()); let all: Vec<PathBuf> = known.iter().map(|k| k.path.clone()).chain(pins.iter().map(PathBuf::from)).chain(drives.iter().map(|d| d.path.clone())).collect(); let lit = here.and_then(|h| h.ancestors().find_map(|a| all.iter().find(|p| same(p, a)).cloned()));
    row(ui, w, r, &mut y, "Home", "house", None, home, vec![]); y += 8.0;
    for k in known.iter() { let on = lit.as_ref() == Some(&k.path); row(ui, w, r, &mut y, k.name, k.icon, Some(&k.path), on, vec![]) }
    if !pins.is_empty() { heading(ui, r, &mut y, "Pinned"); for p in &pins { let path = PathBuf::from(p); let gone = p.clone(); row(ui, w, r, &mut y, &folder_name(&path), "folder", Some(&path), lit.as_ref() == Some(&path), vec![menus::item("pin-off", "Unpin", "", move || settings::change("pins", |s| s.pins.retain(|x| *x != gone)))]) } }
    heading(ui, r, &mut y, "Drives"); for d in drives.iter() { row(ui, w, r, &mut y, &d.name, "hard-drive", Some(&d.path), lit.as_ref() == Some(&d.path), vec![]) }
    y += 8.0; let b = Rect::new(r.x + 8.0, y, r.w - 16.0, ROW - 1.0); ui.row(b, false, El { role: Role::Item, tip: "Opens in File Explorer".into(), ..act("bin", "Recycle Bin", || { shell::explorer("shell:RecycleBinFolder"); }) }); ui.pen.icon("trash-2", Rect::new(b.x + 10.0, b.y, 16.0, b.h), 16.0, p.text2); ui.line("Recycle Bin", Rect::new(b.x + 36.0, b.y, b.w - 44.0, b.h), font(13.0), p.text); y += ROW + 10.0;
    ui.unclip(); w.side_scroll.set(w.side_scroll.get().clamp(0.0, (y - top - r.h).max(0.0)))
}
fn heading(ui: &mut Ui, r: Rect, y: &mut f32, s: &str) { *y += 10.0; let c = ui.p.text2; let b = Rect::new(r.x + 18.0, *y, r.w - 30.0, 24.0); ui.line(s, b, font(11.5).bold(), c); ui.note(s, b); *y += 26.0 }
#[allow(clippy::too_many_arguments)]
fn row(ui: &mut Ui, w: &Rc<Window>, r: Rect, y: &mut f32, name: &str, icon: &'static str, path: Option<&PathBuf>, on: bool, more: Vec<menus::Item>) {
    let b = Rect::new(r.x + 8.0, *y, r.w - 16.0, ROW - 1.0); *y += ROW; let p = ui.p; let place = path.map_or(Place::Home, |p| Place::Folder(p.clone())); let id = format!("side:{}", path.map_or("home".into(), |p| p.to_string_lossy())); if let Some(p) = path { w.takes_drops(b, p.clone()) }
    let k = ui.glide(&format!("on{id}"), if on { 1.0 } else { 0.0 }, 180.0); if k > 0.0 { ui.pen.fill(b, 8.0, p.press.fade(k)) } let (a, c, d) = ((w.clone(), place.clone()), (w.clone(), place.clone()), (w.clone(), place));
    ui.row(b, false, El { role: Role::Item, status: if on { "Here" } else { "" }, middle: Some(Rc::new(move || { c.0.open_tab(c.1.clone(), false); })), right: Some(Rc::new(move || { let mut l = place_menu(&d.0, &d.1); if !more.is_empty() { l.push(menus::line()); l.extend(more.iter().cloned()) } menus::at_mouse(d.0.hwnd(), false, l); })), ..act(id, name, move || a.0.go(a.1.clone())) });
    let ir = Rect::new(b.x + 10.0, b.y, 16.0, b.h); match path.filter(|_| icon == "folder").and_then(|p| icons::place(p, 48)) { Some(i) => ui.pen.picture(&i, ir.center(18.0, 18.0), 1.0), None => ui.pen.icon(icon, ir, 16.0, if on { p.accent_text } else { p.text2 }) } ui.line(name, Rect::new(b.x + 36.0, b.y, b.w - 42.0, b.h), if on { font(13.0).bold() } else { font(13.0) }, p.text);
}
/// What right-clicking a place offers.
pub fn place_menu(w: &Rc<Window>, p: &Place) -> Vec<menus::Item> {
    let (a, b) = ((w.clone(), p.clone()), (w.clone(), p.clone())); let mut l = vec![menus::item("folder-open", "Open", "", move || a.0.go(a.1.clone())), menus::item("plus", "Open in new tab", "", move || { b.0.open_tab(b.1.clone(), true); })]; if let Some(f) = p.folder() { let w = w.clone(); l.push(menus::line()); l.push(menus::item("info", "Properties", "", move || shell::properties(w.hwnd(), std::slice::from_ref(&f)))) } l
}

//! The row of bookmarks under the toolbar. What doesn't fit goes in a menu at the end.
use super::gfx::{Rect, font, measure};
use super::menus::{self, Item, item, line};
use super::popup::Place;
use super::surface::{El, Ui, act};
use super::window::Window;
use super::input;
use crate::core::{bookmarks::{self, Bookmark}, favicons, omnibox};
use std::rc::Rc;

fn title(b: &Bookmark) -> String { if !b.title.is_empty() || b.is_folder() { b.title.clone() } else { omnibox::host_of(b.address()) } }
fn open(w: &Rc<Window>, url: &str, new: bool) { if new { w.open_tab(Some(url), false, None); } else if let Some(t) = w.active() { t.navigate(url); w.focus_page() } }
fn entry(w: &Rc<Window>, b: &Bookmark) -> Item {
    if b.is_folder() { return Item { text: b.title.clone(), icon: "folder", sub: entries(w, b.kids()), ..Default::default() } }
    let (w, url) = (w.clone(), b.address().to_string()); let pic = favicons::get(&url); Item { pic, ..item("globe", if b.title.is_empty() { omnibox::display(&url) } else { b.title.clone() }, "", move || open(&w, &url, false)) }
}
fn entries(w: &Rc<Window>, l: &[Bookmark]) -> Vec<Item> { if l.is_empty() { return vec![item("", "Empty", "", || {}).off_if(true)] } l.iter().map(|b| entry(w, b)).collect() }

pub fn draw(ui: &mut Ui, w: &Rc<Window>, r: Rect) {
    let all: Vec<Bookmark> = bookmarks::root().bar.kids().to_vec(); let p = ui.p; let mut x = r.x; let room = r.right() - 32.0; let mut shown = 0;
    for b in all.iter().take(60) {
        let name = title(b); let tw = measure(&name, font(12.5)).0.min(150.0); let bw = tw + 39.0; if x + bw > room { break } let br = Rect::new(x, r.y + (r.h - 27.0) / 2.0, bw, 27.0); let id = format!("mark{}", b.id);
        let (w1, b1, id1) = (w.clone(), b.clone(), id.clone()); let click = move || if b1.is_folder() { if let Some(e) = w1.surface().el(&id1) { menus::show(w1.hwnd(), w1.private, Place::Left, w1.surface().to_screen(e.rect), (w1.hwnd(), &id1), entries(&w1, b1.kids())); } } else { open(&w1, b1.address(), input::ctrl()) };
        let mut e = El { focusable: true, opens: b.is_folder(), tip: if b.is_folder() { String::new() } else { format!("{name}\n{}", omnibox::display(b.address())) }, ..act(id, name.clone(), click) };
        if !b.is_folder() { let (w, u) = (w.clone(), b.address().to_string()); e.middle = Some(Rc::new(move || open(&w, &u, true))) } let (w2, b2) = (w.clone(), b.clone());
        e.right = Some(Rc::new(move || {
            let mut l = vec![]; let (w, u, id) = (&w2, b2.address().to_string(), b2.id.clone()); if !b2.is_folder() { let (w1, u1) = (w.clone(), u.clone()); l.push(item("plus", "Open in new tab", "", move || open(&w1, &u1, true))); if !w.private { l.push(item("eye-off", "Open in private window", "", move || { crate::app::open_window(true, Some(&u)); })) } }
            let w1 = w.clone(); l.push(item("pencil", "Edit bookmarks", "", move || w1.open_internal("bookmarks"))); l.push(line()); l.push(item("trash-2", "Delete", "", move || bookmarks::remove(&id))); menus::at_mouse(w.hwnd(), w.private, l);
        }));
        ui.row(br, false, e); let ir = Rect::new(br.x + 8.0, br.y, 15.0, br.h); match if b.is_folder() { None } else { favicons::get(b.address()) } { Some(f) => ui.pen.picture(&f, ir.center(15.0, 15.0), 1.0), None => ui.pen.icon(if b.is_folder() { "folder" } else { "globe" }, ir, 14.0, p.text2) }
        ui.line(&name, Rect::new(br.x + 30.0, br.y, tw + 1.0, br.h), font(12.5), p.text); x += bw + 2.0; shown += 1;
    }
    if shown < all.len() { let br = Rect::new(r.right() - 28.0, r.y + (r.h - 26.0) / 2.0, 28.0, 26.0); let (w, rest) = (w.clone(), all[shown..].to_vec()); ui.icon_button(br, "chevron-right", 14.0, p.text, act("moremarks", "More bookmarks", move || { menus::show(w.hwnd(), w.private, Place::Right, w.surface().to_screen(br), (w.hwnd(), "moremarks"), entries(&w, &rest)); })) }
}

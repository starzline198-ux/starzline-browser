use super::{Res, has, jsonfile::JsonFile, new_id, now, omnibox::is_web_url, paths, settings::or_default};
use crate::events::{Event, fire};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, Ref};
use std::collections::HashSet;

#[derive(Clone, Serialize, Deserialize)]
pub struct Bookmark {
    #[serde(default = "new_id")] pub id: String,
    #[serde(default, deserialize_with = "or_default")] pub title: String,
    /// None for a folder.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub children: Option<Vec<Bookmark>>,
    #[serde(default = "now")] pub added: i64,
}
impl Bookmark {
    pub fn folder(title: &str) -> Self { Self { id: new_id(), title: title.into(), url: None, children: Some(vec![]), added: now() } }
    pub fn link(title: &str, url: &str) -> Self { Self { id: new_id(), title: title.into(), url: Some(url.into()), children: None, added: now() } }
    fn named(id: &str, title: &str) -> Self { Self { id: id.into(), ..Self::folder(title) } }
    pub fn is_folder(&self) -> bool { self.children.is_some() }
    pub fn address(&self) -> &str { self.url.as_deref().unwrap_or("") }
    pub fn kids(&self) -> &[Bookmark] { self.children.as_deref().unwrap_or(&[]) }
    fn kids_mut(&mut self) -> &mut Vec<Bookmark> { self.children.get_or_insert_default() }
    /// This one and everything under it.
    pub fn walk<'a>(&'a self, out: &mut Vec<&'a Bookmark>) { out.push(self); for c in self.kids() { c.walk(out) } }
    fn find_mut(&mut self, id: &str) -> Option<&mut Bookmark> { if self.id == id { return Some(self) } self.children.iter_mut().flatten().find_map(|c| c.find_mut(id)) }
    fn parent_mut(&mut self, id: &str) -> Option<&mut Bookmark> { if self.kids().iter().any(|c| c.id == id) { return Some(self) } self.children.iter_mut().flatten().find_map(|c| c.parent_mut(id)) }
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Data { pub bar: Bookmark, pub other: Bookmark }
impl Default for Data { fn default() -> Self { Self { bar: Bookmark::named("bar", "Bookmarks bar"), other: Bookmark::named("other", "Other bookmarks") } } }
impl Data {
    pub fn everything(&self) -> Vec<&Bookmark> { let mut v = vec![]; self.bar.walk(&mut v); self.other.walk(&mut v); v }
    pub fn find(&self, id: &str) -> Option<&Bookmark> { self.everything().into_iter().find(|b| b.id == id) }
    pub fn parent_of(&self, id: &str) -> Option<&Bookmark> { self.everything().into_iter().find(|f| f.kids().iter().any(|c| c.id == id)) }
    pub fn by_url(&self, url: &str) -> Option<&Bookmark> { self.everything().into_iter().find(|b| !b.is_folder() && b.address() == url) }
    pub fn folders(&self) -> Vec<&Bookmark> { self.everything().into_iter().filter(|b| b.is_folder()).collect() }
    fn find_mut(&mut self, id: &str) -> Option<&mut Bookmark> { let Self { bar, other } = self; bar.find_mut(id).or_else(|| other.find_mut(id)) }
    fn parent_mut(&mut self, id: &str) -> Option<&mut Bookmark> { let Self { bar, other } = self; bar.parent_mut(id).or_else(|| other.parent_mut(id)) }
}

thread_local! { static FILE: Cell<Option<&'static JsonFile<Data>>> = const { Cell::new(None) }; }
fn file() -> &'static JsonFile<Data> { FILE.get().expect("bookmarks are loaded first") }
pub fn load() { FILE.set(Some(JsonFile::open(paths::file("bookmarks.json"), 800))); }
pub fn flush() { file().flush() }
pub fn root() -> Ref<'static, Data> { file().get() }
fn touch() { file().changed(); fire(Event::Bookmarks); }

pub fn by_url(url: &str) -> Option<Bookmark> { root().by_url(url).cloned() }
pub fn search(text: &str, limit: usize) -> Vec<Bookmark> {
    let words: Vec<&str> = text.split_whitespace().collect();
    root().everything().into_iter().filter(|b| !b.is_folder() && words.iter().all(|w| has(&b.title, w) || has(b.address(), w))).take(limit).cloned().collect()
}

/// Adds a bookmark, or a folder when there is no address.
pub fn add(title: &str, url: Option<&str>, folder: &str) -> Res<Bookmark> {
    let b = match url {
        Some(u) if !is_web_url(u) && !u.starts_with("file:") => return Err("Only web addresses can be bookmarked".into()),
        Some(u) => Bookmark::link(title, u),
        None => Bookmark::folder(title),
    };
    { let mut d = file().edit(); let id = if d.find(folder).is_some_and(Bookmark::is_folder) { folder } else { "bar" }; if let Some(f) = d.find_mut(id) { f.kids_mut().push(b.clone()) } }
    touch(); Ok(b)
}
pub fn remove(id: &str) { let done = file().edit().parent_mut(id).map(|p| p.kids_mut().retain(|c| c.id != id)).is_some(); if done { touch() } }
pub fn edit(id: &str, title: Option<&str>, url: Option<&str>) -> Res<()> {
    {
        let mut d = file().edit(); if d.parent_of(id).is_none() { return Ok(()) }
        let Some(b) = d.find_mut(id) else { return Ok(()) };
        if let Some(u) = url.filter(|_| !b.is_folder()) { if !is_web_url(u) { return Err("Enter a full web address".into()) } b.url = Some(u.into()) }
        if let Some(t) = title { b.title = t.into() }
    }
    touch(); Ok(())
}
/// Moves something into a folder. A negative index means the end. A folder can't go inside itself.
pub fn move_to(id: &str, folder: &str, mut index: i32) {
    {
        let mut d = file().edit();
        let (Some(b), Some(from), Some(to)) = (d.find(id), d.parent_of(id), d.find(folder)) else { return };
        let mut under = vec![]; b.walk(&mut under); if !to.is_folder() || under.iter().any(|x| x.id == folder) { return }
        let same = from.id == to.id; let Some(old) = from.kids().iter().position(|c| c.id == id) else { return };
        if same && index > old as i32 { index -= 1 }
        let Some(b) = d.parent_mut(id).map(|p| p.kids_mut().remove(old)) else { return };
        if let Some(to) = d.find_mut(folder) { let k = to.kids_mut(); let at = if index < 0 { k.len() } else { (index as usize).min(k.len()) }; k.insert(at, b) }
    }
    touch();
}

/// Merges folders from another browser, skipping addresses already bookmarked. Returns how many were added.
pub fn merge(bar: Option<Bookmark>, other: Option<Bookmark>) -> i32 {
    fn into(dst: &mut Bookmark, src: Bookmark, known: &mut HashSet<String>, n: &mut i32) {
        for c in src.children.into_iter().flatten() {
            if c.is_folder() {
                if let Some(f) = dst.kids_mut().iter_mut().find(|x| x.is_folder() && x.title == c.title) { into(f, c, known, n); continue }
                let mut f = Bookmark::folder(&c.title); into(&mut f, c, known, n); if !f.kids().is_empty() { dst.kids_mut().push(f) }
            } else if is_web_url(c.address()) && known.insert(c.address().into()) { dst.kids_mut().push(c); *n += 1 }
        }
    }
    let mut n = 0;
    { let mut d = file().edit(); let mut known = d.everything().iter().filter_map(|b| b.url.clone()).collect(); if let Some(b) = bar { into(&mut d.bar, b, &mut known, &mut n) } if let Some(o) = other { into(&mut d.other, o, &mut known, &mut n) } }
    touch(); n
}

pub fn escape(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;") }
/// Turns &amp; and friends back into the characters they stand for.
pub fn unescape(s: &str) -> String {
    let mut o = String::with_capacity(s.len()); let mut rest = s;
    while let Some(i) = rest.find('&') {
        o += &rest[..i]; rest = &rest[i..];
        let known = rest.char_indices().take(12).find(|c| c.1 == ';').and_then(|(e, _)| {
            let c = match &rest[1..e] {
                "amp" => '&', "lt" => '<', "gt" => '>', "quot" => '"', "apos" => '\'', "nbsp" => '\u{a0}',
                n => { let n = n.strip_prefix('#')?; char::from_u32(match n.strip_prefix(['x', 'X']) { Some(h) => u32::from_str_radix(h, 16).ok()?, None => n.parse().ok()? })? }
            };
            Some((c, e + 1))
        });
        let (c, len) = known.unwrap_or(('&', 1)); o.push(c); rest = &rest[len..];
    }
    o + rest
}

/// Reads the HTML bookmark file every browser can export.
pub fn parse_html(html: &str) -> Bookmark {
    let low = html.to_ascii_lowercase(); // same byte positions as the original
    let mut stack = vec![Bookmark::folder("Imported")]; let mut pending: Option<Bookmark> = None; let mut at = 0;
    let text = |s: &str| { let mut o = String::new(); let mut tag = false; for c in s.chars() { match c { '<' => tag = true, '>' if tag => tag = false, _ if !tag => o.push(c), _ => {} } } unescape(&o) };
    let close = |stack: &mut Vec<Bookmark>| if stack.len() > 1 && let Some(f) = stack.pop() && let Some(top) = stack.last_mut() { if f.id.is_empty() { top.kids_mut().extend(f.children.into_iter().flatten()) } else { top.kids_mut().push(f) } };
    while let Some(i) = low[at..].find('<').map(|i| i + at) {
        let tag = &low[i..]; let Some(end) = tag.find('>').map(|e| i + e + 1) else { break }; at = end;
        let body = |name: &str| low[end..].find(name).map(|e| end + e);
        if tag.starts_with("<h3") { if let Some(p) = pending.take() && let Some(t) = stack.last_mut() { t.kids_mut().push(p) } if let Some(e) = body("</h3>") { pending = Some(Bookmark::folder(&text(&html[end..e]))); at = e + 5 } }
        else if tag.starts_with("<a ") {
            if let Some(p) = pending.take() && let Some(t) = stack.last_mut() { t.kids_mut().push(p) }
            if let Some(h) = low[i..end].find("href=\"").map(|h| i + h + 6) && let Some(q) = html[h..end].find('"') && let Some(e) = body("</a>") { if let Some(t) = stack.last_mut() { t.kids_mut().push(Bookmark::link(&text(&html[end..e]), &unescape(&html[h..h + q]))) } at = e + 4 }
        }
        // a list with no heading belongs to the folder around it, marked here by an empty id
        else if tag.starts_with("<dl") { stack.push(pending.take().unwrap_or_else(|| Bookmark { id: String::new(), ..Bookmark::folder("") })) }
        else if tag.starts_with("</dl") { if let Some(p) = pending.take() && let Some(t) = stack.last_mut() { t.kids_mut().push(p) } close(&mut stack) }
    }
    while stack.len() > 1 { close(&mut stack) }
    stack.pop().unwrap_or_else(|| Bookmark::folder("Imported"))
}
pub fn to_html() -> String {
    fn write(b: &Bookmark, o: &mut String) {
        if b.is_folder() { *o += &format!("<DT><H3>{}</H3>\n<DL><p>\n", escape(&b.title)); for c in b.kids() { write(c, o) } *o += "</DL><p>\n" }
        else { *o += &format!("<DT><A HREF=\"{}\">{}</A>\n", escape(b.address()), escape(&b.title)) }
    }
    let mut o = String::from("<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n");
    let d = root(); write(&d.bar, &mut o); write(&d.other, &mut o); o + "</DL><p>\n"
}

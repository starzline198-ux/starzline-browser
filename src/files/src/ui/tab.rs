//! One tab: which folder it shows, where it has been, and what's picked out in it.
use super::window::Window;
use crate::core::settings;
use crate::list::{self, Entry, same};
use crate::search::{self, Pattern, Search};
use crate::{app, exec, places, watch};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone, PartialEq, Debug)]
pub enum Place { Home, Folder(PathBuf) }
impl Place {
    pub fn name(&self) -> String { match self { Place::Home => "Home".into(), Place::Folder(p) => folder_name(p) } }
    pub fn folder(&self) -> Option<PathBuf> { if let Place::Folder(p) = self { Some(p.clone()) } else { None } }
}
pub fn folder_name(p: &Path) -> String { p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| places::drives().iter().find(|d| same(&d.path, p)).map_or_else(|| p.to_string_lossy().into_owned(), |d| d.name.clone())) }

struct Spot { place: Place, scroll: f32, picked: Vec<PathBuf> }
#[derive(Default)]
pub struct Tab {
    pub id: u32, pub place: RefCell<Option<Place>>, back: RefCell<Vec<Spot>>, ahead: RefCell<Vec<Spot>>,
    /// What's in the folder, and what's listed: the same, or what a search found.
    base: RefCell<Arc<Vec<Entry>>>, all: RefCell<Arc<Vec<Entry>>>,
    /// Places in `all`, in the order shown.
    shown: RefCell<Rc<Vec<u32>>>, picked: RefCell<BTreeSet<u32>>,
    /// Places in `shown`: where the keyboard is, and where a range started.
    pub cursor: Cell<Option<usize>>, anchor: Cell<Option<usize>>,
    pub scroll: Cell<f32>, pub jump: Cell<bool>, pub reveal: Cell<Option<usize>>, pub busy: Cell<Option<Instant>>, pub wrong: RefCell<Option<String>>, pub query: RefCell<String>, pub looking: Cell<bool>, turn: Cell<u64>,
    /// Changes when a different folder is shown.
    pub visit: Cell<u64>, watch: RefCell<Option<watch::Watch>>, search: RefCell<Option<Search>>, waiting: RefCell<Vec<PathBuf>>, first_scroll: Cell<Option<f32>>,
}
thread_local! { static NEXT: Cell<u32> = const { Cell::new(1) }; }

impl Tab {
    pub fn new(place: Place) -> Rc<Self> { let id = NEXT.get(); NEXT.set(id + 1); let t = Self { id, ..Default::default() }; *t.place.borrow_mut() = Some(place); t.jump.set(true); Rc::new(t) }
    pub fn place(&self) -> Place { self.place.borrow().clone().unwrap_or(Place::Home) }
    pub fn folder(&self) -> Option<PathBuf> { self.place().folder() }
    pub fn can_back(&self) -> bool { !self.back.borrow().is_empty() }
    pub fn can_ahead(&self) -> bool { !self.ahead.borrow().is_empty() }
    pub fn up(&self) -> Option<Place> { match self.place() { Place::Home => None, Place::Folder(p) => Some(p.parent().map_or(Place::Home, |d| Place::Folder(d.into()))) } }
    pub fn searching(&self) -> bool { !self.query.borrow().is_empty() }

    fn spot(&self) -> Spot { Spot { place: self.place(), scroll: self.scroll.get(), picked: self.paths() } }
    pub fn go(self: &Rc<Self>, w: &Rc<Window>, to: Place) {
        let here = self.place(); if here == to && !self.searching() { return self.load(w, true) } if here != to { self.back.borrow_mut().push(self.spot()); self.ahead.borrow_mut().clear() }
        // going up picks out the folder we were just in
        let pick = match (&to, here) { (Place::Folder(p), Place::Folder(was)) if was != *p && was.starts_with(p) => was.ancestors().find(|a| a.parent().is_some_and(|d| same(d, p))).map(|a| vec![a.to_path_buf()]), _ => None }; self.show(w, to, pick.unwrap_or_default(), None)
    }
    pub fn step(self: &Rc<Self>, w: &Rc<Window>, ahead: bool) { let (from, onto) = if ahead { (&self.ahead, &self.back) } else { (&self.back, &self.ahead) }; let Some(s) = from.borrow_mut().pop() else { return }; onto.borrow_mut().push(self.spot()); self.show(w, s.place, s.picked, Some(s.scroll)) }
    fn show(self: &Rc<Self>, w: &Rc<Window>, to: Place, pick: Vec<PathBuf>, scroll: Option<f32>) {
        *self.place.borrow_mut() = Some(to); self.rest(); self.search.borrow_mut().take(); self.query.borrow_mut().clear(); self.looking.set(false); self.clear(); self.scroll.set(0.0); self.jump.set(true); self.first_scroll.set(scroll); *self.waiting.borrow_mut() = pick; w.moved(self); self.load(w, false)
    }
    fn clear(&self) { *self.base.borrow_mut() = Default::default(); *self.all.borrow_mut() = Default::default(); *self.shown.borrow_mut() = Default::default(); self.picked.borrow_mut().clear(); self.cursor.set(None); self.anchor.set(None); *self.wrong.borrow_mut() = None; self.visit.set(self.visit.get() + 1) }

    /// Reads the folder. `keep` is for a folder that's already on screen, which stays there until the new list is ready.
    pub fn load(self: &Rc<Self>, w: &Rc<Window>, keep: bool) {
        let turn = self.turn.get() + 1; self.turn.set(turn); let Some(p) = self.folder() else { self.busy.set(None); places::look(); return w.redraw() };
        if !keep { self.busy.set(Some(Instant::now())); let w = w.clone(); exec::after(250, move || w.redraw()); } let (t, w) = (self.clone(), w.clone()); let (sort, down, hidden) = { let s = settings::cur(); (s.sort.clone(), s.down, s.hidden) };
        exec::spawn(async move {
            let dir = p.clone(); let r = exec::background(move || list::read(&dir).map(|l| { let o = list::order(&l, &sort, down, hidden); (l, o) })).await.unwrap_or_else(|| Err("There wasn't enough memory to read this folder.".into())); if t.turn.get() != turn { return } t.busy.set(None);
            match r {
                Ok((l, o)) => { *t.wrong.borrow_mut() = None; let l = Arc::new(l); *t.base.borrow_mut() = l.clone(); if t.searching() { t.filter(&w, false) } else { t.fill(l, o) } if let Some(s) = t.first_scroll.take() { t.scroll.set(s); t.jump.set(true); t.reveal.set(None) } if t.watch.borrow().is_none() { t.keep_watch(&w) } }
                // it was here a moment ago, so go to the nearest folder that still is
                Err(_) if keep && !p.exists() => { let up = p.ancestors().skip(1).find(|a| a.is_dir()).map_or(Place::Home, |a| Place::Folder(a.into())); w.toast(&format!("{} isn't there any more.", folder_name(&p))); t.show(&w, up, vec![], None) }
                Err(e) => { t.clear(); *t.wrong.borrow_mut() = Some(e) }
            } w.listed(&t)
        })
    }
    /// Only the tab in front is watched. Others are read again when they come to the front.
    fn keep_watch(&self, w: &Rc<Window>) { let front = w.active().is_some_and(|a| a.id == self.id); let id = self.id; let p = self.folder().filter(|_| front); *self.watch.borrow_mut() = p.and_then(|p| watch::start(p, move || exec::send(move || for w in app::windows() { if let Some(t) = w.active().filter(|t| t.id == id) { t.load(&w, true) } }))) }
    pub fn rest(&self) { self.watch.borrow_mut().take(); }

    /// Shows a new list, keeping what was picked.
    fn fill(&self, l: Arc<Vec<Entry>>, order: Vec<u32>) {
        let old = self.all.borrow().clone(); let shown = self.shown.borrow().clone(); let wait = self.waiting.borrow().clone(); let at = self.cursor.get().and_then(|c| shown.get(c)).map(|i| old[*i as usize].path.clone());
        let place: HashMap<&Path, usize> = order.iter().enumerate().map(|(n, i)| (&*l[*i as usize].path, n)).collect(); let found: Vec<usize> = wait.iter().filter_map(|p| place.get(&**p).copied().or_else(|| order.iter().position(|i| same(&l[*i as usize].path, p)))).collect();
        let picked: BTreeSet<u32> = if found.is_empty() { self.picked.borrow().iter().filter_map(|i| old.get(*i as usize)).filter_map(|e| place.get(&*e.path)).map(|n| order[*n]).collect() } else { self.waiting.borrow_mut().clear(); found.iter().map(|n| order[*n]).collect() };
        let cursor = if let Some(f) = found.iter().min() { self.reveal.set(Some(*f)); Some(*f) } else { at.and_then(|p| place.get(&*p).copied()) }; drop(place); self.anchor.set(cursor); self.cursor.set(cursor); *self.picked.borrow_mut() = picked; *self.shown.borrow_mut() = Rc::new(order); *self.all.borrow_mut() = l
    }
    pub fn reorder(&self) { let l = self.all.borrow().clone(); let s = settings::cur().clone(); let o = list::order(&l, &s.sort, s.down, s.hidden); self.fill(l, o) }
    /// Picks these out as soon as they appear in the list.
    pub fn pick_when_there(&self, l: Vec<PathBuf>) { *self.waiting.borrow_mut() = l }

    // ---------- search ----------

    pub fn look_for(self: &Rc<Self>, w: &Rc<Window>, q: &str) {
        let q = q.trim(); if *self.query.borrow() == q { return } *self.query.borrow_mut() = q.into(); self.search.borrow_mut().take(); self.picked.borrow_mut().clear(); self.cursor.set(None); self.scroll.set(0.0); self.jump.set(true);
        if q.is_empty() { self.looking.set(false); let l = self.base.borrow().clone(); *self.all.borrow_mut() = l; *self.shown.borrow_mut() = Default::default(); self.reorder(); w.redraw() } else { self.filter(w, true) }
    }
    fn filter(self: &Rc<Self>, w: &Rc<Window>, deeper: bool) {
        let q = self.query.borrow().clone(); let p = Pattern::new(&q); let mut l: Vec<Entry> = self.base.borrow().iter().filter(|e| p.fits(&e.name)).cloned().collect(); let here = self.folder();
        if !deeper { l.extend(self.all.borrow().iter().filter(|e| !here.as_ref().is_some_and(|f| e.path.parent().is_some_and(|d| same(d, f)))).cloned()) } let s = settings::cur().clone(); let o = list::order(&l, &s.sort, s.down, s.hidden); self.fill(Arc::new(l), o); w.redraw(); if !deeper { return }
        self.looking.set(true); let (t, w) = (self.clone(), w.clone()); exec::after(220, move || {
            if *t.query.borrow() != q { return } let (seen, root) = match t.folder() { Some(p) => (true, p), None => (false, places::profile()) }; let (id, asked) = (t.id, q.clone()); let hidden = settings::cur().hidden;
            *t.search.borrow_mut() = Some(search::start(root, seen, &q, hidden, move |more, end| for w in app::windows() { let t = w.tabs.borrow().iter().find(|t| t.id == id).cloned(); if let Some(t) = t && *t.query.borrow() == asked { t.found(&more, end); w.redraw() } })); w.redraw()
        });
    }
    /// Search results are added at the end, so what's being read doesn't move.
    fn found(&self, more: &[Entry], end: bool) { if end { self.looking.set(false) } if more.is_empty() { return } let mut l = (**self.all.borrow()).clone(); let from = l.len() as u32; l.extend_from_slice(more); let mut o = (**self.shown.borrow()).clone(); o.extend(from..l.len() as u32); *self.all.borrow_mut() = Arc::new(l); *self.shown.borrow_mut() = Rc::new(o) }

    // ---------- what's picked ----------

    pub fn entry(&self, n: usize) -> Option<Entry> { let i = *self.shown.borrow().get(n)?; self.all.borrow().get(i as usize).cloned() }
    pub fn count(&self) -> usize { self.shown.borrow().len() }
    pub fn is_picked(&self, n: usize) -> bool { self.shown.borrow().get(n).is_some_and(|i| self.picked.borrow().contains(i)) }
    /// Everything picked, in the order it's shown.
    pub fn chosen(&self) -> Vec<Entry> { let (l, p) = (self.all.borrow(), self.picked.borrow()); if p.is_empty() { return vec![] } self.shown.borrow().iter().filter(|i| p.contains(i)).map(|i| l[*i as usize].clone()).collect() }
    pub fn paths(&self) -> Vec<PathBuf> { self.chosen().into_iter().map(|e| e.path).collect() }
    /// How many are picked, how big the files among them are, and whether any is a folder.
    pub fn tally(&self) -> (usize, u64, bool) { let (l, p) = (self.all.borrow(), self.picked.borrow()); p.iter().filter_map(|i| l.get(*i as usize)).fold((0, 0, false), |a, e| (a.0 + 1, a.1 + if e.dir { 0 } else { e.size }, a.2 || e.dir)) }
    pub fn picks(&self) -> BTreeSet<u32> { self.picked.borrow().clone() }
    /// These places in the list, on top of what was picked before.
    pub fn pick_these(&self, l: &[usize], before: &BTreeSet<u32>) { let s = self.shown.borrow(); let mut p = before.clone(); p.extend(l.iter().filter_map(|n| s.get(*n))); *self.picked.borrow_mut() = p; if let Some(n) = l.last() { self.cursor.set(Some(*n)); self.anchor.set(l.first().copied()) } }
    pub fn pick_only(&self, n: usize) { let i = self.shown.borrow().get(n).copied(); let mut p = self.picked.borrow_mut(); p.clear(); p.extend(i); self.cursor.set(Some(n)); self.anchor.set(Some(n)) }
    pub fn pick_none(&self) { self.picked.borrow_mut().clear(); self.anchor.set(None) }
    pub fn pick_all(&self) { *self.picked.borrow_mut() = self.shown.borrow().iter().copied().collect() }
    pub fn toggle(&self, n: usize) { if let Some(i) = self.shown.borrow().get(n).copied() { let mut p = self.picked.borrow_mut(); if !p.remove(&i) { p.insert(i); } } self.cursor.set(Some(n)); self.anchor.set(Some(n)) }
    /// From where the range started to here. `add` keeps what was already picked.
    pub fn pick_to(&self, n: usize, add: bool) { let a = self.anchor.get().unwrap_or(n); let s = self.shown.borrow(); if s.is_empty() { return } let (x, y) = (a.min(n), a.max(n).min(s.len() - 1)); let mut p = self.picked.borrow_mut(); if !add { p.clear() } p.extend(&s[x.min(y)..=y]); self.cursor.set(Some(n)); self.anchor.set(Some(a)) }
    /// The next name that starts with what was typed.
    pub fn starts_with(&self, s: &str, next: bool) -> Option<usize> { let s = s.to_lowercase(); let n = self.count(); let from = self.cursor.get().map_or(0, |c| c + next as usize); let (l, o) = (self.all.borrow(), self.shown.borrow()); (0..n).map(|i| (from + i) % n).find(|i| l[o[*i] as usize].name.to_lowercase().starts_with(&s)) }
}

//! Finds files by name, in a folder and everything inside it. Only names are looked at, never what's in a file.
use crate::exec;
use crate::list::{self, Entry};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const MOST: usize = 5000;
/// Stops looking when dropped.
pub struct Search(Arc<AtomicBool>);
impl Drop for Search { fn drop(&mut self) { self.0.store(true, Ordering::Relaxed) } }

/// "tax 2025" finds names with both. With * or ? it's a pattern, like *.pdf
pub struct Pattern { words: Vec<String>, wild: Option<Vec<char>> }
impl Pattern {
    pub fn new(q: &str) -> Self { let q = q.trim().to_lowercase(); if q.contains(['*', '?']) { Self { words: vec![], wild: Some(q.chars().collect()) } } else { Self { words: q.split_whitespace().map(String::from).collect(), wild: None } } }
    pub fn fits(&self, name: &str) -> bool { let n = name.to_lowercase(); match &self.wild { Some(w) => glob(w, &n.chars().collect::<Vec<_>>()), None => self.words.iter().all(|w| n.contains(w)) } }
}
fn glob(p: &[char], s: &[char]) -> bool {
    let (mut i, mut j, mut star) = (0, 0, None); while j < s.len() { if i < p.len() && (p[i] == '?' || p[i] == s[j]) && p[i] != '*' { i += 1; j += 1 } else if i < p.len() && p[i] == '*' { star = Some((i, j)); i += 1 } else if let Some((a, b)) = star { i = a + 1; j = b + 1; star = Some((a, b + 1)) } else { return false } } p[i..].iter().all(|c| *c == '*')
}

/// Looks through `root` and the folders below it. `seen` says what's directly in it is on screen already. `tell` runs on the interface thread with what was found since last time, and whether that's all.
pub fn start(root: PathBuf, seen: bool, q: &str, hidden: bool, tell: impl Fn(Vec<Entry>, bool) + Send + Sync + 'static) -> Search {
    let stop = Arc::new(AtomicBool::new(false)); let (halt, pattern, tell) = (stop.clone(), Pattern::new(q), Arc::new(tell));
    let _ = std::thread::Builder::new().spawn(move || {
        let mut todo = VecDeque::from([(root, seen)]); let (mut batch, mut total, mut sent) = (vec![], 0, Instant::now()); let give = |b: Vec<Entry>, end| { let t = tell.clone(); exec::send(move || t(b, end)) };
        while let Some((dir, first)) = todo.pop_front() {
            if halt.load(Ordering::Relaxed) { return } let Ok(l) = list::read(&dir) else { continue };
            for e in l { if e.hidden() && !hidden { continue } if e.dir && !e.link() && !e.online() { todo.push_back((e.path.clone(), false)) } if !first && pattern.fits(&e.name) { batch.push(e); total += 1 } if total >= MOST { give(batch, true); return } }
            if !batch.is_empty() && sent.elapsed() > Duration::from_millis(200) { give(std::mem::take(&mut batch), false); sent = Instant::now() }
        }
        give(batch, true)
    }); Search(stop)
}

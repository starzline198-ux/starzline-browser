//! Browsing history in SQLite. Times are Unix milliseconds.
use super::{Res, now, omnibox, paths, sqlite::{Arg, Row, Sqlite}};
use serde::Serialize;
use std::cell::RefCell;

#[derive(Clone, Serialize, Default)]
pub struct Entry { pub id: i64, pub url: String, pub title: String, pub time: i64, pub visits: i64 }

thread_local! { static DB: RefCell<Option<Sqlite>> = const { RefCell::new(None) }; }
fn with<T: Default>(what: &str, f: impl FnOnce(&Sqlite) -> Res<T>) -> T {
    DB.with(|d| match &*d.borrow() { Some(db) => f(db).unwrap_or_else(|e| { paths::log(format!("History, {what}: {e}")); T::default() }), None => T::default() })
}

const SETUP: &[&str] = &[
    "PRAGMA journal_mode=WAL", "PRAGMA synchronous=NORMAL", "PRAGMA cache_size=-512", "PRAGMA secure_delete=ON",
    "CREATE TABLE IF NOT EXISTS urls(id INTEGER PRIMARY KEY, url TEXT UNIQUE NOT NULL, title TEXT NOT NULL DEFAULT '', visits INTEGER NOT NULL DEFAULT 0, typed INTEGER NOT NULL DEFAULT 0, last INTEGER NOT NULL)",
    "CREATE TABLE IF NOT EXISTS visits(id INTEGER PRIMARY KEY, url_id INTEGER NOT NULL, time INTEGER NOT NULL, UNIQUE(url_id, time))",
    "CREATE INDEX IF NOT EXISTS visits_time ON visits(time)",
    "CREATE INDEX IF NOT EXISTS urls_last ON urls(last)",
];
pub fn open() {
    let path = paths::file("history.db");
    let init = || -> Res<Sqlite> { let db = Sqlite::open(&path)?; for s in SETUP { db.run(s, &[])?; } Ok(db) };
    let db = init().or_else(|e| {
        // a damaged history file must not stop the browser from starting
        paths::log(format!("Opening history: {e}")); let _ = std::fs::rename(&path, path.with_file_name(format!("history.db.damaged-{}", now()))); init()
    });
    if let Err(e) = &db { paths::log(format!("Opening history again: {e}")) }
    DB.with(|d| *d.borrow_mut() = db.ok());
}
pub fn close() { DB.with(|d| *d.borrow_mut() = None); }

pub fn recordable(url: &str) -> bool { url.len() < 4096 && omnibox::is_web_url(url) }

pub fn add(url: &str, title: &str, typed: bool) {
    if !recordable(url) { return }
    let t = now();
    with("adding", |db| {
        db.run("INSERT INTO urls(url,title,visits,typed,last) VALUES(?1,?2,1,?3,?4) ON CONFLICT(url) DO UPDATE SET visits=visits+1, typed=typed+?3, last=?4, title=CASE WHEN ?2='' THEN title ELSE ?2 END", &[url.into(), title.into(), (typed as i64).into(), t.into()])?;
        db.run("INSERT OR IGNORE INTO visits(url_id,time) SELECT id,?2 FROM urls WHERE url=?1", &[url.into(), t.into()])
    });
}
pub fn set_title(url: &str, title: &str) { if !title.is_empty() && recordable(url) { with("naming", |db| db.run("UPDATE urls SET title=?2 WHERE url=?1", &[url.into(), title.into()])); } }

/// SQL that needs every word to appear in the address or title, and the patterns for it.
fn words(text: &str, from: usize) -> (String, Vec<String>) {
    let pats: Vec<String> = text.split_whitespace().take(6).map(|w| format!("%{}%", w.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))).collect();
    let sql = (1..=pats.len()).map(|i| { let n = from + i; format!(" AND (u.url LIKE ?{n} ESCAPE '\\' OR u.title LIKE ?{n} ESCAPE '\\')") }).collect();
    (sql, pats)
}
fn entry(r: &Row) -> Entry { Entry { id: r.int(0), url: r.str(1), title: r.str(2), time: r.int(3), visits: r.int(4) } }
fn end(to: i64) -> i64 { if to <= 0 { i64::MAX } else { to } }

/// Visits, newest first. from and to bound the visit time.
pub fn search(text: &str, from: i64, to: i64, limit: i64, offset: i64) -> Vec<Entry> {
    let (w, p) = words(text, 4); let mut a: Vec<Arg> = vec![from.into(), end(to).into(), limit.into(), offset.into()]; a.extend(p.iter().map(Arg::from));
    with("searching", |db| db.query(&format!("SELECT v.id,u.url,u.title,v.time,u.visits FROM visits v JOIN urls u ON u.id=v.url_id WHERE v.time>=?1 AND v.time<?2{w} ORDER BY v.time DESC LIMIT ?3 OFFSET ?4"), &a, entry))
}
/// Best matches for the address bar: often visited, recently visited, and typed addresses first.
pub fn suggest(text: &str, limit: i64) -> Vec<Entry> {
    let (w, p) = words(text, 2); let mut a: Vec<Arg> = vec![now().into(), limit.into()]; a.extend(p.iter().map(Arg::from));
    with("suggesting", |db| db.query(&format!("SELECT u.id,u.url,u.title,u.last,u.visits FROM urls u WHERE 1{w} ORDER BY (u.typed*4+min(u.visits,40))*100.0/(1+(?1-u.last)/86400000.0/7) DESC LIMIT ?2"), &a, entry))
}
pub fn recent(limit: i64) -> Vec<Entry> { with("recent", |db| db.query("SELECT id,url,title,last,visits FROM urls WHERE title<>'' ORDER BY last DESC LIMIT ?1", &[limit.into()], entry)) }
pub fn top(limit: i64) -> Vec<Entry> { with("top", |db| db.query("SELECT id,url,title,last,visits FROM urls ORDER BY visits DESC, last DESC LIMIT ?1", &[limit.into()], entry)) }

const TIDY: &str = "DELETE FROM urls WHERE id NOT IN (SELECT url_id FROM visits)";
/// The address of a visit.
pub fn address_of(visit: i64) -> Option<String> { with("reading", |db| db.query("SELECT u.id,u.url,u.title,u.last,u.visits FROM urls u JOIN visits v ON v.url_id=u.id WHERE v.id=?1", &[visit.into()], entry)).into_iter().next().map(|e| e.url) }
pub fn delete_visit(id: i64) { with("deleting", |db| { db.run("DELETE FROM visits WHERE id=?1", &[id.into()])?; db.run(TIDY, &[]) }); }
pub fn delete_url(url: &str) { with("deleting", |db| { db.run("DELETE FROM visits WHERE url_id IN (SELECT id FROM urls WHERE url=?1)", &[url.into()])?; db.run("DELETE FROM urls WHERE url=?1", &[url.into()]) }); }
pub fn clear(from: i64, to: i64) { with("clearing", |db| { db.run("DELETE FROM visits WHERE time>=?1 AND time<?2", &[from.into(), end(to).into()])?; db.run(TIDY, &[])?; db.run("PRAGMA wal_checkpoint(TRUNCATE)", &[]) }); }

/// Adds visits from another browser. Safe to run twice: the same visit is only stored once.
pub fn import(mut visits: Vec<Entry>) -> Res<i32> {
    visits.retain(|v| v.time > 0 && recordable(&v.url));
    DB.with(|d| {
        let d = d.borrow(); let db = d.as_ref().ok_or("History isn't open")?;
        db.run_many("INSERT INTO urls(url,title,visits,last) VALUES(?1,?2,0,?3) ON CONFLICT(url) DO UPDATE SET last=max(last,?3), title=CASE WHEN title='' THEN ?2 ELSE title END", visits.iter().map(|v| vec![(&v.url).into(), (&v.title).into(), v.time.into()]))?;
        let n = db.run_many("INSERT OR IGNORE INTO visits(url_id,time) SELECT id,?2 FROM urls WHERE url=?1", visits.iter().map(|v| vec![(&v.url).into(), v.time.into()]))?;
        db.run("UPDATE urls SET visits=(SELECT count(*) FROM visits WHERE url_id=urls.id)", &[])?; Ok(n)
    })
}

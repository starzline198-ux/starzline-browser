//! A very small wrapper over the SQLite that ships inside Windows, so we carry no database of our own.
use super::Res;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::marker::PhantomData;
use std::path::Path;
use std::ptr::{null, null_mut};

type Db = *mut c_void;
type St = *mut c_void;
#[link(name = "winsqlite3", kind = "raw-dylib")]
unsafe extern "system" {
    fn sqlite3_open_v2(file: *const c_char, db: *mut Db, flags: c_int, vfs: *const c_char) -> c_int;
    fn sqlite3_close_v2(db: Db) -> c_int;
    fn sqlite3_busy_timeout(db: Db, ms: c_int) -> c_int;
    fn sqlite3_prepare_v2(db: Db, sql: *const c_char, n: c_int, st: *mut St, tail: *mut *const c_char) -> c_int;
    fn sqlite3_step(st: St) -> c_int;
    fn sqlite3_finalize(st: St) -> c_int;
    fn sqlite3_reset(st: St) -> c_int;
    fn sqlite3_bind_text(st: St, i: c_int, v: *const c_char, n: c_int, free: isize) -> c_int;
    fn sqlite3_bind_int64(st: St, i: c_int, v: i64) -> c_int;
    fn sqlite3_column_text(st: St, i: c_int) -> *const u8;
    fn sqlite3_column_bytes(st: St, i: c_int) -> c_int;
    fn sqlite3_column_int64(st: St, i: c_int) -> i64;
    fn sqlite3_errmsg(db: Db) -> *const c_char;
    fn sqlite3_changes(db: Db) -> c_int;
}
const ROW: c_int = 100;
const DONE: c_int = 101;
/// Tells SQLite to copy text it is given.
const COPY: isize = -1;

pub enum Arg<'a> { S(&'a str), I(i64) }
impl<'a> From<&'a str> for Arg<'a> { fn from(v: &'a str) -> Self { Arg::S(v) } }
impl<'a> From<&'a String> for Arg<'a> { fn from(v: &'a String) -> Self { Arg::S(v) } }
impl From<i64> for Arg<'_> { fn from(v: i64) -> Self { Arg::I(v) } }

pub struct Sqlite(Db);
/// Finalises itself, so an early return can't leak it.
struct Stmt<'d>(St, PhantomData<&'d Sqlite>);
impl Drop for Stmt<'_> { fn drop(&mut self) { unsafe { sqlite3_finalize(self.0); } } }
/// One row of a result. Only valid inside the callback it is given to.
pub struct Row<'s>(St, PhantomData<&'s ()>);
impl Row<'_> {
    pub fn str(&self, i: i32) -> String {
        // the pointer is good until the next step, and SQLite says how many bytes it holds
        unsafe { let p = sqlite3_column_text(self.0, i); if p.is_null() { return String::new() } String::from_utf8_lossy(std::slice::from_raw_parts(p, sqlite3_column_bytes(self.0, i) as usize)).into_owned() }
    }
    pub fn int(&self, i: i32) -> i64 { unsafe { sqlite3_column_int64(self.0, i) } }
}

impl Sqlite {
    pub fn open(path: &Path) -> Res<Self> {
        let p = CString::new(path.to_string_lossy().as_bytes()).map_err(super::say)?; let mut db = null_mut();
        let rc = unsafe { sqlite3_open_v2(p.as_ptr(), &mut db, 6, null()) };
        let me = Sqlite(db);
        if rc != 0 { return Err(format!("Can't open database: {}", me.error())) }
        unsafe { sqlite3_busy_timeout(db, 2000); }
        Ok(me)
    }
    fn error(&self) -> String { if self.0.is_null() { return "out of memory".into() } unsafe { CStr::from_ptr(sqlite3_errmsg(self.0)) }.to_string_lossy().into_owned() }
    fn prepare(&self, sql: &str) -> Res<Stmt<'_>> {
        let q = CString::new(sql).map_err(super::say)?; let mut st = null_mut();
        if unsafe { sqlite3_prepare_v2(self.0, q.as_ptr(), -1, &mut st, null_mut()) } != 0 { return Err(self.error()) }
        Ok(Stmt(st, PhantomData))
    }
    fn bind(st: &Stmt, args: &[Arg]) {
        for (i, a) in args.iter().enumerate() { let i = i as c_int + 1; unsafe { match a { Arg::S(s) => sqlite3_bind_text(st.0, i, s.as_ptr().cast(), s.len() as c_int, COPY), Arg::I(n) => sqlite3_bind_int64(st.0, i, *n) }; } }
    }
    fn finish(&self, st: &Stmt, mut each: impl FnMut()) -> Res<()> {
        loop { match unsafe { sqlite3_step(st.0) } { ROW => each(), DONE => return Ok(()), _ => return Err(self.error()) } }
    }
    /// Runs a statement and says how many rows it changed.
    pub fn run(&self, sql: &str, args: &[Arg]) -> Res<i32> { let st = self.prepare(sql)?; Self::bind(&st, args); self.finish(&st, || {})?; Ok(unsafe { sqlite3_changes(self.0) }) }
    /// Runs one statement for many rows inside a transaction: all of them or none.
    pub fn run_many<'a>(&self, sql: &str, rows: impl Iterator<Item = Vec<Arg<'a>>>) -> Res<i32> {
        self.run("BEGIN", &[])?;
        let all = (|| { let st = self.prepare(sql)?; let mut n = 0; for r in rows { Self::bind(&st, &r); self.finish(&st, || {})?; unsafe { n += sqlite3_changes(self.0); sqlite3_reset(st.0); } } Ok(n) })();
        self.run(if all.is_ok() { "COMMIT" } else { "ROLLBACK" }, &[])?; all
    }
    pub fn query<T>(&self, sql: &str, args: &[Arg], mut map: impl FnMut(&Row) -> T) -> Res<Vec<T>> {
        let st = self.prepare(sql)?; Self::bind(&st, args); let mut out = vec![]; let row = Row(st.0, PhantomData);
        self.finish(&st, || out.push(map(&row)))?; Ok(out)
    }
}
impl Drop for Sqlite { fn drop(&mut self) { if !self.0.is_null() { unsafe { sqlite3_close_v2(self.0); } } } }

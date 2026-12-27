//! The only place that changes anybody's files. Windows does the work, so its own progress window, questions, Recycle Bin and
//! administrator prompt all behave as they do in File Explorer. Nothing in this program writes to or deletes a person's file any other way.
use crate::core::paths::log;
use crate::exec;
use crate::list::{inside, same};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;
use windows::Win32::Foundation::HWND;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{CreatePopupMenu, DestroyMenu};
use windows::core::{HRESULT, HSTRING, PCSTR, PCWSTR, Ref, Result, implement, s};

#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    Copy { what: Vec<PathBuf>, to: PathBuf }, Move { what: Vec<PathBuf>, to: PathBuf },
    /// To the Recycle Bin, unless `forever`, which Windows asks about first.
    Delete { what: Vec<PathBuf>, forever: bool },
    Rename { what: PathBuf, name: String }, NewFolder { at: PathBuf, name: String }, NewFile { at: PathBuf, name: String },
    /// Each back to exactly where it came from.
    PutBack(Vec<(PathBuf, PathBuf)>),
    /// Out of the Recycle Bin: the name it has in there, and where it was.
    Restore(Vec<(PathBuf, PathBuf)>),
}
#[derive(Clone, Debug)]
pub struct Undo { pub what: &'static str, pub job: Job }
#[derive(Default, Debug)]
pub struct Done { /** What now exists because of this. */ pub made: Vec<PathBuf>, pub undo: Option<Undo> }

/// Tests name one folder, and then nothing outside it can be changed, whatever goes wrong.
static ONLY: OnceLock<PathBuf> = OnceLock::new();
pub fn only_in(p: PathBuf) { let _ = ONLY.set(p.canonicalize().map(|p| crate::list::tidy(&p.to_string_lossy())).expect("the test folder exists")); }
pub fn testing() -> bool { ONLY.get().is_some() }
/// The real place a path leads to, links followed, even if the last part doesn't exist yet.
fn real(p: &Path) -> PathBuf { for a in p.ancestors() { if let Ok(r) = a.canonicalize() { let r = crate::list::tidy(&r.to_string_lossy()); let rest = p.strip_prefix(a).unwrap_or(Path::new("")); return if rest.as_os_str().is_empty() { r } else { r.join(rest) } } } p.into() }
fn allowed(p: &Path) -> bool { let Some(root) = ONLY.get() else { return true }; let up = p.parent().map(real); up.is_some_and(|u| inside(&u, root)) || same(&real(p), root) }

pub fn bad_name(n: &str) -> Option<&'static str> {
    let stem = n.split('.').next().unwrap_or("").trim().to_uppercase(); let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit());
    if n.trim().is_empty() { Some("A name can't be empty.") } else if n.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) || n.chars().any(|c| (c as u32) < 32) { Some("A name can't have any of these in it: \\ / : * ? \" < > |") } else if device { Some("Windows keeps that name for itself.") } else if n.trim_end_matches(['.', ' ']).is_empty() { Some("A name can't be only dots and spaces.") } else { None }
}

/// Whether this may go ahead. Changes nothing.
pub fn check(j: &Job) -> std::result::Result<(), String> {
    let (all, dest): (Vec<&Path>, Option<&Path>) = match j {
        Job::Copy { what, to } | Job::Move { what, to } => (what.iter().map(|p| &**p).collect(), Some(to)), Job::Delete { what, .. } => (what.iter().map(|p| &**p).collect(), None), Job::Rename { what, .. } => (vec![what], None),
        Job::NewFolder { at, .. } | Job::NewFile { at, .. } => (vec![], Some(at)), Job::PutBack(l) => (l.iter().flat_map(|x| [&*x.0, &*x.1]).collect(), None), Job::Restore(l) => (l.iter().map(|x| &*x.1).collect(), None),
    };
    if all.iter().any(|p| p.parent().is_none()) && !matches!(j, Job::Copy { .. }) { return Err("A whole drive can't be moved, renamed or deleted here.".into()) }
    if let Job::Rename { name, .. } | Job::NewFolder { name, .. } | Job::NewFile { name, .. } = j && let Some(w) = bad_name(name) { return Err(w.into()) }
    if all.into_iter().chain(dest).any(|p| !allowed(p)) { log(format!("Refused outside the test folder: {j:?}")); return Err("That's outside the test folder.".into()) }
    if let Some(t) = dest && !t.is_dir() { return Err("The folder it was going to isn't there any more.".into()) } Ok(())
}

/// Does it away from the interface, which stays usable. Says what was made and how to take it back.
pub async fn run(owner: HWND, j: Job) -> std::result::Result<Done, String> {
    check(&j)?; let h = owner.0 as isize;
    // on a roomy thread of its own, because Windows runs other programs' add-ons in there
    exec::background(move || std::thread::Builder::new().stack_size(4 << 20).spawn(move || unsafe { let _ = OleInitialize(None); let r = perform(HWND(h as *mut _), &j); OleUninitialize(); r }).map_err(|e| e.to_string())?.join().map_err(|_| "Something went wrong.".to_string())?).await.unwrap_or_else(|| Err("There wasn't enough memory to start.".into()))
}

/// What happened to one item.
struct Note { from: PathBuf, to: Option<PathBuf>, ok: bool }
#[implement(IFileOperationProgressSink)]
struct Sink(Rc<RefCell<Vec<Note>>>);
pub fn path_of(i: &IShellItem) -> Option<PathBuf> { unsafe { let p = i.GetDisplayName(SIGDN_FILESYSPATH).ok()?; let s = p.to_string().ok(); CoTaskMemFree(Some(p.0.cast())); s.map(PathBuf::from) } }
impl Sink { fn note(&self, from: Ref<IShellItem>, to: Ref<IShellItem>, r: HRESULT) { if let Some(f) = from.as_ref().and_then(path_of) { self.0.borrow_mut().push(Note { from: f, to: to.as_ref().and_then(path_of), ok: r.is_ok() }) } } }
type R = Result<()>;
impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn PostRenameItem(&self, _: u32, i: Ref<IShellItem>, _: &PCWSTR, r: HRESULT, n: Ref<IShellItem>) -> R { self.note(i, n, r); Ok(()) }
    fn PostMoveItem(&self, _: u32, i: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, r: HRESULT, n: Ref<IShellItem>) -> R { self.note(i, n, r); Ok(()) }
    fn PostCopyItem(&self, _: u32, i: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR, r: HRESULT, n: Ref<IShellItem>) -> R { self.note(i, n, r); Ok(()) }
    fn PostDeleteItem(&self, _: u32, i: Ref<IShellItem>, r: HRESULT, n: Ref<IShellItem>) -> R { self.note(i, n, r); Ok(()) }
    fn PostNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: &PCWSTR, _: u32, r: HRESULT, n: Ref<IShellItem>) -> R { if let Some(p) = n.as_ref().and_then(path_of) { self.0.borrow_mut().push(Note { from: PathBuf::new(), to: Some(p), ok: r.is_ok() }) } Ok(()) }
    fn StartOperations(&self) -> R { Ok(()) } fn FinishOperations(&self, _: HRESULT) -> R { Ok(()) } fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> R { Ok(()) }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> R { Ok(()) } fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> R { Ok(()) }
    fn PreDeleteItem(&self, _: u32, _: Ref<IShellItem>) -> R { Ok(()) } fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> R { Ok(()) }
    fn UpdateProgress(&self, _: u32, _: u32) -> R { Ok(()) } fn ResetTimer(&self) -> R { Ok(()) } fn PauseTimer(&self) -> R { Ok(()) } fn ResumeTimer(&self) -> R { Ok(()) }
}

pub fn item(p: &Path) -> Result<IShellItem> { unsafe { SHCreateItemFromParsingName(&HSTRING::from(p.components().as_path().iter().collect::<PathBuf>().as_os_str()), None) } }
fn perform(owner: HWND, j: &Job) -> std::result::Result<Done, String> { unsafe {
    if let Job::Restore(l) = j { return restore(owner, l) }
    let start = || -> Result<(IFileOperation, Rc<RefCell<Vec<Note>>>)> { let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?; let notes: Rc<RefCell<Vec<Note>>> = Default::default(); let sink: IFileOperationProgressSink = Sink(notes.clone()).into(); op.Advise(&sink)?; if !owner.is_invalid() { op.SetOwnerWindow(owner)? } Ok((op, notes)) };
    let (op, notes) = start().map_err(|e| e.message())?; let mut flags = FOF_NOCONFIRMMKDIR | FOFX_SHOWELEVATIONPROMPT | FOFX_ADDUNDORECORD;
    // what was already there: undoing must never touch it, even if the new thing was merged into it
    let mut there: Vec<PathBuf> = vec![]; let mut look = |p: PathBuf| if std::fs::symlink_metadata(&p).is_ok() { there.push(p) };
    let mut fill = || -> Result<()> { match j {
        Job::Copy { what, to } => { let t = item(to)?; if what.iter().any(|p| p.parent().is_some_and(|d| same(d, to))) { flags |= FOF_RENAMEONCOLLISION | FOFX_PRESERVEFILEEXTENSIONS } for p in what { if let Some(n) = p.file_name() { look(to.join(n)) } op.CopyItem(&item(p)?, &t, PCWSTR::null(), None)? } }
        Job::Move { what, to } => { let t = item(to)?; for p in what { if p.parent().is_some_and(|d| same(d, to)) { continue } if let Some(n) = p.file_name() { look(to.join(n)) } op.MoveItem(&item(p)?, &t, PCWSTR::null(), None)? } }
        Job::PutBack(l) => for (from, to) in l { let (Some(d), Some(n)) = (to.parent(), to.file_name()) else { continue }; look(to.clone()); op.MoveItem(&item(from)?, &item(d)?, &HSTRING::from(n), None)? },
        Job::Delete { what, forever } => { if !forever { flags |= FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOF_WANTNUKEWARNING } for p in what { op.DeleteItem(&item(p)?, None)? } }
        Job::Rename { what, name } => { if what.file_name().is_some_and(|n| n.to_string_lossy() == *name) { return Ok(()) } if let Some(d) = what.parent() && !same(&d.join(name), what) { look(d.join(name)) } op.RenameItem(&item(what)?, &HSTRING::from(name), None)? }
        Job::NewFolder { at, name } => { flags |= FOF_RENAMEONCOLLISION; op.NewItem(&item(at)?, FILE_ATTRIBUTE_DIRECTORY.0, &HSTRING::from(name), PCWSTR::null(), None)? }
        Job::NewFile { at, name } => { flags |= FOF_RENAMEONCOLLISION; op.NewItem(&item(at)?, FILE_ATTRIBUTE_NORMAL.0, &HSTRING::from(name), PCWSTR::null(), None)? }
        Job::Restore(_) => {}
    } Ok(()) };
    fill().map_err(|e| gone(&e))?; op.SetOperationFlags(flags).map_err(|e| e.message())?; let r = op.PerformOperations(); let stopped = op.GetAnyOperationsAborted().is_ok_and(|b| b.as_bool());
    let notes = std::mem::take(&mut *notes.borrow_mut()); let done = sum_up(j, &notes, &there);
    // Windows has already told the person about problems it met on the way, and "nothing to do" isn't one
    if let Err(e) = r && !stopped && notes.is_empty() && e.code() != E_UNEXPECTED_ { return Err(gone(&e)) } Ok(done)
} }
const E_UNEXPECTED_: HRESULT = HRESULT(0x8000FFFFu32 as i32);
fn gone(e: &windows::core::Error) -> String { if matches!(e.code().0 as u32, 0x80070002 | 0x80070003) { "It isn't there any more.".into() } else { e.message() } }

/// Works out from what Windows reported what can be taken back, and how.
fn sum_up(j: &Job, notes: &[Note], there: &[PathBuf]) -> Done {
    let was = |p: &Path| there.iter().any(|t| same(t, p)); let of = |p: &Path| notes.iter().find(|n| n.ok && same(&n.from, p)).and_then(|n| n.to.clone());
    match j {
        Job::Copy { what, .. } => { let made: Vec<_> = what.iter().filter_map(|p| of(p)).collect(); let new: Vec<_> = made.iter().filter(|p| !was(p)).cloned().collect(); Done { undo: (!new.is_empty()).then_some(Undo { what: "copy", job: Job::Delete { what: new, forever: false } }), made } }
        Job::Move { what, .. } => { let pairs: Vec<_> = what.iter().filter_map(|p| of(p).map(|n| (n, p.clone()))).collect(); let made = pairs.iter().map(|p| p.0.clone()).collect(); let back: Vec<_> = pairs.into_iter().filter(|p| !was(&p.0)).collect(); Done { made, undo: (!back.is_empty()).then_some(Undo { what: "move", job: Job::PutBack(back) }) } }
        Job::PutBack(l) => Done { made: l.iter().filter_map(|p| of(&p.0)).collect(), undo: None },
        Job::Delete { what, .. } => { let bin: Vec<_> = what.iter().filter_map(|p| of(p).map(|b| (b, p.clone()))).collect(); Done { made: vec![], undo: (!bin.is_empty()).then_some(Undo { what: "delete", job: Job::Restore(bin) }) } }
        Job::Rename { what, .. } => { let made = of(what); let old = what.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(); Done { undo: made.clone().filter(|p| !was(p)).map(|p| Undo { what: "rename", job: Job::Rename { what: p, name: old } }), made: made.into_iter().collect() } }
        Job::NewFolder { .. } | Job::NewFile { .. } => { let made: Vec<_> = notes.iter().filter(|n| n.ok).filter_map(|n| n.to.clone()).collect(); Done { undo: (!made.is_empty()).then(|| Undo { what: "new item", job: Job::Delete { what: made.clone(), forever: false } }), made } }
        Job::Restore(_) => Done::default(),
    }
}

/// Presses "Restore" on things in the Recycle Bin.
fn restore(owner: HWND, l: &[(PathBuf, PathBuf)]) -> std::result::Result<Done, String> { unsafe {
    let find = || -> Result<Vec<(IShellItem, PathBuf)>> {
        let bin: IShellItem = SHGetKnownFolderItem(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, None)?; let all: IEnumShellItems = bin.BindToHandler(None, &BHID_EnumItems)?; let mut out = vec![];
        loop { let mut one = [None]; let mut n = 0; if all.Next(&mut one, Some(&mut n)).is_err() || n == 0 { break } let Some(i) = one[0].take() else { break }; if let Some(p) = path_of(&i) && let Some(x) = l.iter().find(|x| same(&x.0, &p)) { out.push((i, x.1.clone())); if out.len() == l.len() { break } } } Ok(out)
    };
    let found = find().map_err(|e| e.message())?; if found.is_empty() { return Err("It isn't in the Recycle Bin any more.".into()) } let mut made = vec![];
    for (i, to) in found {
        let go = || -> Result<()> { let m: IContextMenu = i.BindToHandler(None, &BHID_SFUIObject)?; let menu = CreatePopupMenu()?; let r = m.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL).ok().and_then(|_| m.InvokeCommand(&CMINVOKECOMMANDINFO { cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32, hwnd: owner, lpVerb: PCSTR(s!("undelete").0), nShow: 1, ..Default::default() })); let _ = DestroyMenu(menu); r };
        match go() { Ok(()) if std::fs::symlink_metadata(&to).is_ok() => made.push(to), Ok(()) => {} Err(e) => log(format!("Restoring: {e}")) }
    }
    if made.is_empty() { Err("Windows couldn't put it back. It's still in the Recycle Bin.".into()) } else { Ok(Done { made, undo: None }) }
} }
/// For tests: does it here and now, and only in the test folder.
#[cfg(test)]
pub fn now(j: &Job) -> std::result::Result<Done, String> { assert!(testing(), "tests may only touch the test folder"); check(j)?; let _ = unsafe { OleInitialize(None) }; perform(HWND::default(), j) }
/// For tests: what could be undone if Windows reported this. Changes nothing. Each pair is where something was and where it went; `there` was in the way already.
#[cfg(test)]
pub fn pretend(j: &Job, went: &[(&str, &str)], there: &[&str]) -> Done { sum_up(j, &went.iter().map(|(a, b)| Note { from: a.into(), to: Some(b.into()), ok: true }).collect::<Vec<_>>(), &there.iter().map(PathBuf::from).collect::<Vec<_>>()) }

//! Everything here happens in a folder made for the purpose, and `ops` refuses to touch anything outside it. What a test puts in the Recycle Bin it takes out again.
use crate::app::{Ask, meaning};
use crate::ops::{self, Job};
use crate::search::Pattern;
use crate::{drop, list};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn root() -> &'static Path { static R: OnceLock<PathBuf> = OnceLock::new(); R.get_or_init(|| { let p = std::env::temp_dir().join(format!("starzline-files-test-{}", std::process::id())); fs::create_dir(&p).expect("a new folder"); ops::only_in(p.clone()); p }) }
/// A new folder for one test.
fn folder(n: &str) -> PathBuf { let p = root().join(n); fs::create_dir(&p).unwrap(); p }
fn put(p: &Path, s: &str) -> PathBuf { fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(p, s).unwrap(); p.into() }
fn names(p: &Path) -> Vec<String> { let mut v: Vec<_> = fs::read_dir(p).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect(); v.sort(); v }
fn text(p: impl AsRef<Path>) -> String { fs::read_to_string(p).unwrap() }
fn undo(d: ops::Done) -> ops::Done { ops::now(&d.undo.expect("it can be undone").job).unwrap() }

#[test]
fn copies_and_undoes() {
    let d = folder("copy"); let a = put(&d.join("from/a.txt"), "one"); put(&d.join("from/sub/b.txt"), "two"); fs::create_dir(d.join("to")).unwrap();
    let r = ops::now(&Job::Copy { what: vec![a.clone(), d.join("from/sub")], to: d.join("to") }).unwrap(); assert_eq!(names(&d.join("to")), ["a.txt", "sub"]); assert_eq!(text(d.join("to/sub/b.txt")), "two"); assert_eq!(r.made.len(), 2);
    let bin = undo(r); assert!(names(&d.join("to")).is_empty()); assert_eq!(text(&a), "one"); assert_eq!(text(d.join("from/sub/b.txt")), "two"); undo(bin); assert_eq!(names(&d.join("to")), ["a.txt", "sub"])
}
#[test]
fn a_copy_in_the_same_folder_gets_a_new_name() { let d = folder("twice"); let a = put(&d.join("a.txt"), "one"); let r = ops::now(&Job::Copy { what: vec![a.clone()], to: d.clone() }).unwrap(); assert_eq!(names(&d).len(), 2); assert_ne!(r.made[0], a); assert_eq!(text(&r.made[0]), "one") }
#[test]
fn moves_and_puts_back() { let d = folder("move"); let a = put(&d.join("x/a.txt"), "one"); fs::create_dir(d.join("y")).unwrap(); let r = ops::now(&Job::Move { what: vec![a.clone()], to: d.join("y") }).unwrap(); assert!(!a.exists()); assert_eq!(text(d.join("y/a.txt")), "one"); undo(r); assert_eq!(text(&a), "one"); assert!(names(&d.join("y")).is_empty()) }
#[test]
fn renames_and_back() {
    let d = folder("rename"); let a = put(&d.join("a.txt"), "one"); let r = ops::now(&Job::Rename { what: a.clone(), name: "b.md".into() }).unwrap(); assert_eq!(names(&d), ["b.md"]); assert_eq!(r.made, [d.join("b.md")]); undo(r); assert_eq!(names(&d), ["a.txt"]);
    let r = ops::now(&Job::Rename { what: a, name: "A.txt".into() }).unwrap(); assert_eq!(names(&d), ["A.txt"]); undo(r); assert_eq!(names(&d), ["a.txt"])
}
#[test]
fn deleted_things_go_to_the_recycle_bin_and_come_back() {
    let d = folder("delete"); let a = put(&d.join("a.txt"), "one"); put(&d.join("sub/deep/b.txt"), "two"); let r = ops::now(&Job::Delete { what: vec![a.clone(), d.join("sub")], forever: false }).unwrap(); assert!(names(&d).is_empty());
    assert!(matches!(&r.undo.as_ref().unwrap().job, Job::Restore(l) if l.len() == 2 && l.iter().all(|x| x.0.to_string_lossy().to_lowercase().contains("$recycle.bin")))); let r = undo(r); assert_eq!(r.made.len(), 2); assert_eq!(text(&a), "one"); assert_eq!(text(d.join("sub/deep/b.txt")), "two")
}
#[test]
fn makes_folders_and_files() { let d = folder("new"); let one = Job::NewFolder { at: d.clone(), name: "New folder".into() }; let a = ops::now(&one).unwrap(); let b = ops::now(&one).unwrap(); assert_eq!(names(&d).len(), 2); assert_ne!(a.made, b.made); let f = ops::now(&Job::NewFile { at: d.clone(), name: "New text file.txt".into() }).unwrap(); assert_eq!(fs::metadata(&f.made[0]).unwrap().len(), 0) }
/// Only asks whether these would be allowed. None of them is ever started.
#[test]
fn would_never_leave_the_test_folder() {
    let d = folder("guard"); let a = d.join("a.txt"); let out = std::env::temp_dir(); let ok = |j: Job| ops::check(&j).is_ok(); assert!(ok(Job::Copy { what: vec![a.clone()], to: d.clone() }));
    assert!(!ok(Job::Copy { what: vec![a.clone()], to: out.clone() })); assert!(!ok(Job::Move { what: vec![a.clone()], to: out.clone() })); assert!(!ok(Job::Move { what: vec![out.join("x")], to: d.clone() })); assert!(!ok(Job::PutBack(vec![(a, out.join("a.txt"))]))); assert!(!ok(Job::NewFolder { at: out.clone(), name: "x".into() })); assert!(!ok(Job::Rename { what: d.join("..").join("..").join("x"), name: "y".into() }))
}
/// A copied folder that Windows merged into one already there must not be deleted by undoing the copy.
#[test]
fn undo_spares_what_was_there() {
    let j = Job::Copy { what: vec![r"C:\a\pics".into(), r"C:\a\new".into()], to: r"C:\b".into() }; let d = ops::pretend(&j, &[(r"C:\a\pics", r"C:\b\pics"), (r"C:\a\new", r"C:\b\new")], &[r"C:\b\PICS"]); assert_eq!(d.undo.unwrap().job, Job::Delete { what: vec![r"C:\b\new".into()], forever: false });
    let j = Job::Move { what: vec![r"C:\a\pics".into()], to: r"C:\b".into() }; assert!(ops::pretend(&j, &[(r"C:\a\pics", r"C:\b\pics")], &[r"C:\b\pics"]).undo.is_none())
}

#[test]
fn orders_like_windows() {
    let d = folder("order"); for (n, s) in [("file10.txt", "aaa"), ("file2.txt", "a"), ("File1.pdf", "aa")] { put(&d.join(n), s); } fs::create_dir(d.join("zebra")).unwrap(); let l = list::read(&d).unwrap(); let show = |sort, down| list::order(&l, sort, down, false).into_iter().map(|i| l[i as usize].name.clone()).collect::<Vec<_>>();
    assert_eq!(show("name", false), ["zebra", "File1.pdf", "file2.txt", "file10.txt"]); assert_eq!(show("name", true), ["zebra", "file10.txt", "file2.txt", "File1.pdf"]); assert_eq!(show("size", true), ["zebra", "file10.txt", "File1.pdf", "file2.txt"]); assert_eq!(show("kind", false), ["zebra", "File1.pdf", "file2.txt", "file10.txt"]);
    let e = l.iter().find(|e| e.name == "File1.pdf").unwrap(); assert_eq!((e.shown(true), e.shown(false), &*e.ending()), ("File1.pdf", "File1", "pdf")); assert!(list::when(e.time).starts_with("Today ")); assert!(list::read(&d.join("no")).unwrap_err().contains("isn't here"))
}
#[test]
fn addresses() {
    for (a, b) in [("C:", r"C:\"), (r"C:\", r"C:\"), ("C:\\\"", r"C:\"), (r"\\?\C:\Windows\", r"C:\Windows"), ("C:/Windows/System32/", r"C:\Windows\System32"), (r#""C:\Program Files""#, r"C:\Program Files")] { assert_eq!(list::tidy(a), Path::new(b), "{a}") } assert!(list::same(Path::new(r"C:\ÄB"), Path::new(r"c:\äb"))); assert!(list::inside(Path::new(r"C:\a\b"), Path::new(r"c:\A"))); assert!(!list::inside(Path::new(r"C:\ab"), Path::new(r"C:\a")));
    assert_eq!(meaning(""), Ask::Folder(None)); assert_eq!(meaning("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"), Ask::Folder(None)); assert_eq!(meaning("shell:RecycleBinFolder"), Ask::Other("shell:RecycleBinFolder".into())); assert!(!matches!(meaning("file:///C:/Windows/notepad.exe"), Ask::Other(_))); assert_eq!(meaning(r"C:\Windows\"), Ask::Folder(Some(r"C:\Windows".into()))); assert_eq!(meaning(r"C:\Windows\notepad.exe"), Ask::Pick(r"C:\Windows\notepad.exe".into())); assert_eq!(meaning("C:\""), Ask::Folder(Some(r"C:\".into())));
    assert_eq!(crate::ui::window::expand("%SystemRoot%\\Fonts & 5% %nope%").to_lowercase(), "c:\\windows\\fonts & 5% %nope%")
}
#[test]
fn names_windows_wont_take() { for n in ["", "  ", "a/b", "a:b", "con", "NUL.txt", "com1", "...", "a\nb"] { assert!(ops::bad_name(n).is_some(), "{n:?}") } for n in ["a", ".env", "console", "com", "ü (1).txt"] { assert!(ops::bad_name(n).is_none(), "{n}") } }
#[test]
fn finds_by_name() { let f = |q, n| Pattern::new(q).fits(n); assert!(f("tax 25", "2025 Tax return.pdf")); assert!(!f("tax 26", "2025 Tax.pdf")); assert!(f("*.PDF", "a.b.pdf")); assert!(!f("*.pdf", "pdf.txt")); assert!(f("a?c*", "abcdef")); assert!(!f("a?c", "abcd")); assert!(f("*a*b*", "xxaxxbxx")) }
#[test]
fn drops_move_or_copy() {
    let l = [PathBuf::from(r"C:\a\x")]; let e = |to: &str, c, s| drop::effect(&l, Path::new(to), c, s); assert_eq!(e(r"C:\b", false, false), Some(true)); assert_eq!(e(r"D:\b", false, false), Some(false)); assert_eq!(e(r"C:\b", true, false), Some(false)); assert_eq!(e(r"D:\b", false, true), Some(true)); assert_eq!(e(r"C:\a", false, false), None); assert_eq!(e(r"C:\a", true, false), Some(false)); assert_eq!(e(r"C:\a\x", false, false), None); assert_eq!(e(r"C:\a\x\deep", true, false), None)
}

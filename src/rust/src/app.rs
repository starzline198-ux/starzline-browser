//! Starting up, the list of windows, and shutting down.
use crate::core::{accounts, bookmarks, downloads, history, omnibox::resolve, paths::{self, log, mark}, session::{self, Gone, SavedWindow}, settings, now, wide};
use crate::engine::tab::{Prompt, Tab};
use crate::ui::{popup, theme, window::Window};
use crate::{events, exec};
use std::cell::{Cell, RefCell};
use std::io::Write;
use std::rc::{Rc, Weak};
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::*;
use windows::Win32::Security::Cryptography::{BCRYPT_SHA1_ALG_HANDLE, BCryptHash};
use windows::Win32::Security::*;
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND, ReadFile};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::Pipes::*;
use windows::Win32::System::Recovery::{REGISTER_APPLICATION_RESTART_FLAGS, RegisterApplicationRestart};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
thread_local! { static WINDOWS: RefCell<Vec<Rc<Window>>> = const { RefCell::new(vec![]) }; static LAST: RefCell<Weak<Window>> = const { RefCell::new(Weak::new()) }; static QUITTING: Cell<bool> = const { Cell::new(false) }; }
pub fn windows() -> Vec<Rc<Window>> { WINDOWS.with(|w| w.borrow().clone()) }
pub fn count() -> usize { WINDOWS.with(|w| w.borrow().len()) }
pub fn all_tabs() -> Vec<Rc<Tab>> { windows().iter().flat_map(|w| w.tabs.borrow().clone()).collect() }
pub fn set_last(w: &Rc<Window>) { LAST.with(|l| *l.borrow_mut() = Rc::downgrade(w)) }

pub fn main() -> i32 {
    let (mut dir, mut private, mut urls, mut back) = (None, false, vec![], None);
    let mut args = std::env::args().skip(1);
    // whatever follows --url is one address, so a link can never be read as an option
    while let Some(a) = args.next() { if a == "--url" { let u = args.by_ref().collect::<Vec<_>>().join(" "); if !u.is_empty() { urls.push(u) } } else if let Some(d) = a.strip_prefix("--data-dir=") { dir = Some(d.trim_matches('"').to_string()) } else if a == "--private" { private = true } else if a == "--updated" || a == "--update-failed" { back = Some(a == "--updated") } else if !a.starts_with("--") { urls.push(a) } }
    if let Err(e) = paths::init(dir.as_deref()) { unsafe { MessageBoxW(None, &HSTRING::from(format!("Starzline couldn't use its folder: {e}")), w!("Starzline"), MB_OK | MB_ICONERROR); } return 1 } let name = channel();
    unsafe {
        // one running copy per profile: links opened from other programs are handed to it
        let Ok(m) = CreateMutexW(None, true, &HSTRING::from(format!("Local\\{name}"))) else { return 1 }; if GetLastError() == ERROR_ALREADY_EXISTS { match forward(&name, private, &urls, m) { Handed::Over => return 0, Handed::Nobody => { WaitForSingleObject(m, 8000); } Handed::Ours => {} } } let _ = SetCurrentProcessExplicitAppUserModelID(w!("Starzline.Browser")); let _named = CreateMutexW(None, false, w!("StarzlineBrowserRunning")); // the name the installer looks for
        if let Err(e) = OleInitialize(None) { log(format!("Windows components: {e}")) }
    }
    let ui = unsafe { GetCurrentThreadId() }; std::panic::set_hook(Box::new(move |i| { log(format!("Unhandled: {i}")); if unsafe { GetCurrentThreadId() } == ui { let _ = std::panic::catch_unwind(|| session::save(false)); } }));
    mark("main"); exec::init(); settings::load(); bookmarks::load(); history::open(); downloads::load(); accounts::load(); session::load(); theme::init(); events::listen(|e| for w in windows() { w.hear(e) });
    mark("files read"); open(private, &urls, back.is_some()); mark("window made"); for w in windows() { let _ = unsafe { windows::Win32::Graphics::Gdi::UpdateWindow(w.hwnd()) }; } mark("window painted"); listen(name); let _ = unsafe { RegisterApplicationRestart(w!("--restarted"), REGISTER_APPLICATION_RESTART_FLAGS(0)) }; if let Some(worked) = back { crate::update::finished(worked) } crate::update::start(); run(); flush(); history::close(); crate::update::finish(); 0
}
fn channel() -> String { let s = format!("{}{}", paths::data().to_string_lossy().to_lowercase(), std::env::var("USERNAME").unwrap_or_default()); let mut h = [0u8; 20]; let _ = unsafe { BCryptHash(BCRYPT_SHA1_ALG_HANDLE, None, s.as_bytes(), &mut h) }; format!("Starzline-{}", h[..10].iter().map(|b| format!("{b:02X}")).collect::<String>()) }
fn flush() { settings::flush(); bookmarks::flush(); downloads::flush(); accounts::flush() }

fn run() { unsafe {
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).0 > 0 {
        if (m.message == WM_KEYDOWN || m.message == WM_SYSKEYDOWN) && exec::guard(|| key(m.hwnd, m.wParam.0 as u16)).unwrap_or(false) { continue } let _ = TranslateMessage(&m); DispatchMessageW(&m);
    }
} }
/// Shortcuts come before whatever control has the keyboard. Pages report theirs separately.
fn key(h: HWND, k: u16) -> bool { if popup::key(k) { return true } let root = unsafe { GetAncestor(h, GA_ROOTOWNER) }; windows().iter().find(|w| w.hwnd() == root).is_some_and(|w| w.key(k)) }

fn open(private: bool, urls: &[String], again: bool) {
    let url = |u: &String| resolve(u, false).url; let (done, startup) = { let s = settings::cur(); (s.welcome_done, s.startup.clone()) }; let prev = session::previous(); let had: Vec<_> = prev.windows.into_iter().filter(|w| !w.tabs.is_empty()).collect();
    // windows from last time that don't come back by themselves can still be reopened
    let later = |l: &[SavedWindow]| l.iter().filter(|w| worth(w)).map(|w| session::gone(Gone { what: w.clone(), time: now(), ..Default::default() })).collect::<Vec<_>>();
    if private { later(&had); open_window(true, urls.first().map(url).as_deref()); return }
    if !done { if let Some(w) = open_window(false, Some("starzline://welcome/")) { for u in urls { w.open_tab(Some(&url(u)), false, None); } } return }
    if !had.is_empty() && (again || startup == "restore") { for s in &had { restore(s) } if let Some(w) = windows().first() { for u in urls { w.open_tab(Some(&url(u)), true, None); } } return }
    let ids = later(&had); let first = urls.first().map(url); let Some(w) = open_window(false, first.as_deref().or(if startup == "home" { None } else { Some("starzline://newtab/") })) else { return }; for u in urls.iter().skip(1) { w.open_tab(Some(&url(u)), false, None); }
    if !ids.is_empty() && !prev.clean && let Some(t) = w.active() { t.ask(Prompt { icon: "history", text: "Starzline didn't close properly last time.".into(), stays: true, buttons: vec![("Restore tabs", Rc::new(move || for id in &ids { if let Some(g) = session::take(Some(*id)) { restore(&g.what) } }), true)], dismissed: None }) }
}
fn restore(s: &SavedWindow) { if let Some(w) = create(false) { fill(&w, s) } }
/// Only the tab in front loads. The rest wait until they're looked at.
fn fill(w: &Rc<Window>, s: &SavedWindow) { let l: Vec<_> = s.tabs.iter().map(|t| w.open_saved(t, None, false)).collect(); if let Some(t) = l.get((s.active.max(0) as usize).min(l.len().saturating_sub(1))) { w.activate(t) } }
/// Brings a closed window back. If the one in front has nothing in it but a new tab, the tabs go there.
pub fn reopen(g: &Gone, front: &Rc<Window>) {
    let blank = { let l = front.tabs.borrow(); if l.len() == 1 && l[0].address().starts_with("starzline://newtab") { Some(l[0].clone()) } else { None } };
    let Some(w) = (if blank.is_some() { Some(front.clone()) } else { create(false) }) else { session::gone(g.clone()); return }; session::rehome(g.home, w.id); fill(&w, &g.what); if let Some(t) = blank { w.close_tab(&t, false) } w.focus_page()
}
fn worth(w: &SavedWindow) -> bool { w.tabs.iter().any(|t| crate::core::omnibox::is_web_url(&t.url) || t.url.starts_with("file:")) }
/// What a window has open, to save.
fn saved(w: &Rc<Window>) -> SavedWindow {
    let l: Vec<_> = w.tabs.borrow().iter().filter(|t| { let u = t.address(); !u.is_empty() && !u.starts_with("starzline://welcome") }).cloned().collect(); let front = w.active(); SavedWindow { active: l.iter().position(|t| front.as_ref().is_some_and(|f| f.id == t.id)).unwrap_or(0) as i32, tabs: l.iter().map(|t| t.save()).collect() }
}
fn create(private: bool) -> Option<Rc<Window>> { create_at(private, None) }
/// An empty window, for a tab that is moving to it. One given a place on the screen is being dragged there, and stays in the background until it's let go.
pub fn create_at(private: bool, at: Option<(i32, i32, i32, i32)>) -> Option<Rc<Window>> { let Some(w) = Window::create(private, at) else { log("A window couldn't be made"); return None }; WINDOWS.with(|l| l.borrow_mut().push(w.clone())); set_last(&w); if !private && !QUITTING.get() { session::collect(collect) } Some(w) }
pub fn open_window(private: bool, url: Option<&str>) -> Option<Rc<Window>> { let w = create(private)?; w.open_tab(Some(&url.map_or_else(|| if private { "starzline://private/".into() } else { w.home_url() }, String::from)), true, None); if url.is_none() { w.address.focus_all() } Some(w) }
fn collect() -> Vec<SavedWindow> { windows().iter().filter(|w| !w.private && !w.tabs.borrow().is_empty()).map(saved).collect() }

/// Called while the window's tabs still exist.
pub fn closing(w: &Rc<Window>) {
    let all = windows(); if !w.private && !QUITTING.get() && all.iter().filter(|x| !x.private).count() == 1 { session::save(true); session::pause() } // what to bring back is the last normal window, even if private ones stay open
    if !w.private { let what = saved(w); if worth(&what) { session::gone(Gone { what, time: now(), home: w.id, ..Default::default() }); } } // after the save above, so the last window isn't kept twice
    WINDOWS.with(|l| l.borrow_mut().retain(|x| !Rc::ptr_eq(x, w))); let left = windows(); if LAST.with(|l| l.borrow().upgrade()).is_none_or(|x| Rc::ptr_eq(&x, w)) && let Some(x) = left.last() { set_last(x) } if w.private && !left.iter().any(|x| x.private) { downloads::forget_private() }
}
pub fn closed(_w: &Rc<Window>) { if count() == 0 { unsafe { PostQuitMessage(0) } } else if QUITTING.get() { exec::post(quit) } else { session::changed() } }
/// Closes every window. One that has a question to ask holds the rest up until it's answered.
pub fn quit() { if !QUITTING.replace(true) { session::save(true); session::pause() } if let Some(w) = windows().last() { w.close() } }
/// Before restarting for an update: asks if anything open would be lost by it. Not being able to tell counts as yes.
pub async fn may_restart() -> bool {
    let mut typed = 0; for t in all_tabs() { if t.awake() && crate::core::omnibox::is_web_url(&t.address()) && (!t.capture().await || t.unsent_typing()) { typed += 1 } } let private = windows().iter().filter(|w| w.private).count(); let running = downloads::all().iter().filter(|d| d.running()).count(); let mut lost = vec![];
    if typed > 0 { lost.push(if typed == 1 { "What you've typed on one of your tabs may be lost.".to_string() } else { format!("What you've typed on {typed} tabs may be lost.") }) } if running > 0 { lost.push(if running == 1 { "A download will stop.".into() } else { format!("{running} downloads will stop.") }) } if private > 0 { lost.push("Your private windows will close and won't come back.".into()) }
    if !lost.is_empty() { let Some(w) = LAST.with(|l| l.borrow().upgrade()).or_else(|| windows().pop()) else { return false }; if crate::ui::dialogs::ask(w.hwnd(), w.private, "Update now?", &lost.join(" "), &[("Later", false), ("Update now", true)]).await != Some("Update now") { return false } }
    for w in windows() { w.let_go() } true
}
/// The person chose to keep a window open.
pub fn stay_open() { if QUITTING.replace(false) { session::collect(collect); session::changed() } }
/// Windows is shutting down or signing out.
pub fn session_ending() { session::save(true); flush() }

pub fn set_icons(h: HWND, private: bool) { unsafe {
    let me = GetModuleHandleW(None).unwrap_or_default(); for (which, size) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] { let n = windows::Win32::UI::HiDpi::GetSystemMetricsForDpi(size, windows::Win32::UI::HiDpi::GetDpiForWindow(h)); if let Ok(i) = LoadImageW(Some(me.into()), PCWSTR((1 + private as usize) as *const u16), IMAGE_ICON, n, n, LR_SHARED) { SendMessageW(h, WM_SETICON, Some(WPARAM(which as usize)), Some(LPARAM(i.0 as isize))); } }
} }

// ---------- one running copy: links opened from other programs arrive here ----------

enum Handed { /** The running copy took it. */ Over, /** Nothing answered. */ Nobody, /** The running copy was a different version, and has closed to make room. */ Ours }
/// The program a process was started from.
fn exe_of(pid: u32) -> Option<String> { unsafe {
    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?; let mut b = [0u16; 1024]; let mut n = b.len() as u32; let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n); let _ = CloseHandle(h); r.ok()?; Some(String::from_utf16_lossy(&b[..n as usize]).to_lowercase())
} }
/// The browser windows a program has open.
fn windows_of(pid: u32) -> Vec<HWND> {
    struct Look(u32, Vec<HWND>);
    extern "system" fn each(h: HWND, l: LPARAM) -> windows::core::BOOL { unsafe {
        let look = &mut *(l.0 as *mut Look); let mut p = 0; GetWindowThreadProcessId(h, Some(&mut p)); let tool = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
        if p == look.0 && IsWindowVisible(h).as_bool() && !tool && GetWindow(h, GW_OWNER).is_err() && GetWindowTextLengthW(h) > 0 { look.1.push(h) } true.into()
    } }
    let mut look = Look(pid, vec![]); let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut look as *mut Look as isize)) }; look.1
}
/// Hands over to the copy that's already running. Two versions can't share a profile, so if it's a different one, the person chooses which to use.
fn forward(name: &str, private: bool, urls: &[String], free: HANDLE) -> Handed {
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) }; let mut s = String::from(if private { "private\n" } else { "normal\n" }); for u in urls { let full = std::path::Path::new(u).canonicalize().ok().map(|p| p.to_string_lossy().trim_start_matches(r"\\?\").to_string()); s += &full.unwrap_or_else(|| u.clone()); s.push('\n') }
    for _ in 0..45 { if let Ok(mut f) = std::fs::OpenOptions::new().write(true).open(format!(r"\\.\pipe\{name}")) {
        use std::os::windows::io::AsRawHandle; let mut pid = 0; let known = unsafe { GetNamedPipeServerProcessId(HANDLE(f.as_raw_handle()), &mut pid) }.is_ok(); let other = known && matches!((exe_of(pid), exe_of(std::process::id())), (Some(a), Some(b)) if a != b);
        if other {
            let say = |text: PCWSTR, how| unsafe { MessageBoxW(None, text, w!("Starzline"), how | MB_SETFOREGROUND) }; let open = windows_of(pid);
            // closing several windows one by one would only bring the last one back
            if open.len() > 1 { say(w!("Another version of Starzline is open with more than one window.\n\nChoose Exit in its menu so all of them are kept, then open this one again."), MB_OK | MB_ICONINFORMATION); return Handed::Over }
            if say(w!("Another version of Starzline is already open.\n\nClose it and open this one? If it's downloading, or you're in the middle of typing something, finish that first."), MB_YESNO | MB_ICONQUESTION) == IDYES {
                // the line to it stays open until it has gone, so it isn't told to open anything
                for h in open { let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) }; } let r = unsafe { WaitForSingleObject(free, 30_000) }; if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED { return Handed::Ours }
                say(w!("The other Starzline is still open. Close it yourself, then try again."), MB_OK | MB_ICONINFORMATION); return Handed::Over
            }
        }
        return if f.write_all(s.as_bytes()).is_ok() { Handed::Over } else { Handed::Nobody }
    } std::thread::sleep(Duration::from_millis(100)) } Handed::Nobody
}
/// This account's number, so that nobody else signed in to the PC can use the pipe.
fn my_sid() -> Option<String> { unsafe {
    let mut t = HANDLE::default(); OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).ok()?; let mut b = [0u64; 32]; let mut n = 0; let r = GetTokenInformation(t, TokenUser, Some(b.as_mut_ptr().cast()), 256, &mut n); let _ = CloseHandle(t); r.ok()?;
    let mut p = PWSTR::null(); ConvertSidToStringSidW((*(b.as_ptr() as *const TOKEN_USER)).User.Sid, &mut p).ok()?; let s = p.to_string().ok(); let _ = LocalFree(Some(HLOCAL(p.0.cast()))); s
} }
fn listen(name: String) { std::thread::spawn(move || unsafe {
    let Some(sid) = my_sid() else { return log("Listener: no account number") }; let mut sd = PSECURITY_DESCRIPTOR::default(); let rule = wide(&format!("D:P(A;;GA;;;{sid})")); if let Err(e) = ConvertStringSecurityDescriptorToSecurityDescriptorW(PCWSTR(rule.as_ptr()), 1, &mut sd, None) { return log(format!("Listener: {e}")) }
    let sa = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: false.into() }; let p = CreateNamedPipeW(&HSTRING::from(format!(r"\\.\pipe\{name}")), PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, 0, 65536, 0, Some(&sa)); if p.is_invalid() { return log(format!("Listener: {}", windows::core::Error::from_thread())) }
    loop {
        if ConnectNamedPipe(p, None).is_err() && GetLastError() != ERROR_PIPE_CONNECTED { std::thread::sleep(Duration::from_secs(1)); continue } let mut all = vec![]; let mut b = [0u8; 4096]; let mut n = 0; while all.len() < 1 << 20 && ReadFile(p, Some(&mut b), Some(&mut n), None).is_ok() && n > 0 { all.extend_from_slice(&b[..n as usize]) } let _ = DisconnectNamedPipe(p);
        let l: Vec<String> = String::from_utf8_lossy(&all).lines().filter(|l| !l.is_empty()).map(String::from).collect(); if !l.is_empty() { exec::send(move || receive(l[0] == "private", &l[1..])) }
    }
}); }
fn receive(private: bool, urls: &[String]) {
    let url = |u: &String| resolve(u, false).url; let first = urls.first().map(url); if private { open_window(true, first.as_deref()); return } let last = LAST.with(|l| l.borrow().upgrade()).filter(|w| !w.private && count() > 0).or_else(|| windows().into_iter().rev().find(|w| !w.private));
    let (w, rest) = match last { Some(w) if !urls.is_empty() => (w, urls), _ => { let Some(w) = open_window(false, first.as_deref()) else { return }; (w, urls.get(1..).unwrap_or_default()) } }; for u in rest { w.open_tab(Some(&url(u)), true, None); } w.show_in_front()
}

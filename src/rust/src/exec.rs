//! Runs everything on the one interface thread: small tasks, timers, and work handed back from other threads.
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake, Waker};
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

type Job = Box<dyn FnOnce()>;
type SendJob = Box<dyn FnOnce() + Send>;
type Task = Pin<Box<dyn Future<Output = ()>>>;

static WINDOW: AtomicIsize = AtomicIsize::new(0);
static INBOX: Mutex<VecDeque<SendJob>> = Mutex::new(VecDeque::new());
const WAKE: u32 = WM_APP + 1;

thread_local! {
    static JOBS: RefCell<VecDeque<Job>> = const { RefCell::new(VecDeque::new()) };
    static TASKS: RefCell<HashMap<u64, Option<Task>>> = RefCell::new(HashMap::new()); // None while it's running
    static AGAIN: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    static TIMERS: RefCell<HashMap<usize, Job>> = RefCell::new(HashMap::new());
    static NEXT: Cell<u64> = const { Cell::new(1) };
}

/// Runs one piece of work. If it breaks, that's logged and the rest of the browser carries on.
pub fn guard<T>(f: impl FnOnce() -> T) -> Option<T> { std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok() }
fn next() -> u64 { NEXT.with(|n| { let v = n.get(); n.set(v + 1); v }) }
fn window() -> Option<HWND> { let h = WINDOW.load(Ordering::Acquire); (h != 0).then_some(HWND(h as *mut _)) }
fn nudge() { if let Some(h) = window() { unsafe { let _ = PostMessageW(Some(h), WAKE, WPARAM(0), LPARAM(0)); } } }

/// Must be called once on the interface thread before anything else here.
pub fn init() {
    unsafe {
        let class = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w!("StarzlineWork"), ..Default::default() };
        RegisterClassW(&class);
        if let Ok(h) = CreateWindowExW(Default::default(), w!("StarzlineWork"), w!(""), Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None) {
            WINDOW.store(h.0 as isize, Ordering::Release);
        }
    }
    nudge();
}

extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WAKE => { drain(); LRESULT(0) }
        WM_TIMER => {
            unsafe { let _ = KillTimer(Some(h), w.0); }
            let job = TIMERS.with(|t| t.borrow_mut().remove(&w.0));
            if let Some(j) = job { guard(j); }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(h, m, w, l) },
    }
}

fn drain() {
    // only what was waiting when we started, so work that queues more work can't starve the window
    let mut n = JOBS.with(|q| q.borrow().len());
    while n > 0 { let Some(j) = JOBS.with(|q| q.borrow_mut().pop_front()) else { break }; guard(j); n -= 1; }
    let sent: Vec<_> = INBOX.lock().unwrap().drain(..).collect();
    for j in sent { guard(j); }
}

/// Runs after the current event has been handled.
pub fn post(f: impl FnOnce() + 'static) { JOBS.with(|q| q.borrow_mut().push_back(Box::new(f))); nudge(); }
/// Hands work from any thread to the interface thread.
pub fn send(f: impl FnOnce() + Send + 'static) { INBOX.lock().unwrap().push_back(Box::new(f)); nudge(); }

/// A timer that fires once. Dropping the handle doesn't cancel it; `cancel` does.
#[derive(Clone, Copy, PartialEq)]
pub struct Timer(usize);
pub fn after(ms: u32, f: impl FnOnce() + 'static) -> Timer {
    let id = next() as usize;
    TIMERS.with(|t| t.borrow_mut().insert(id, Box::new(f)));
    if let Some(h) = window() { unsafe { SetTimer(Some(h), id, ms, None); } }
    Timer(id)
}
impl Timer {
    pub fn cancel(self) {
        let gone = TIMERS.with(|t| t.borrow_mut().remove(&self.0));
        if gone.is_some() && let Some(h) = window() { unsafe { let _ = KillTimer(Some(h), self.0); } }
    }
}

struct TaskWaker(u64);
impl Wake for TaskWaker { fn wake(self: Arc<Self>) { let id = self.0; send(move || poll(id)); } }

fn poll(id: u64) {
    let Some(slot) = TASKS.with(|m| m.borrow_mut().get_mut(&id).map(Option::take)) else { return };
    // Windows can deliver messages in the middle of a task. News for that same task has to wait until it stops, not get lost.
    let Some(mut t) = slot else { return AGAIN.with(|a| a.borrow_mut().push(id)) };
    let waker = Waker::from(Arc::new(TaskWaker(id)));
    let waiting = guard(|| t.as_mut().poll(&mut Context::from_waker(&waker)).is_pending()) == Some(true);
    let again = AGAIN.with(|a| { let mut a = a.borrow_mut(); let n = a.len(); a.retain(|x| *x != id); a.len() < n });
    if waiting { TASKS.with(|m| m.borrow_mut().insert(id, Some(t))); if again { send(move || poll(id)) } } else { TASKS.with(|m| m.borrow_mut().remove(&id)); }
}
/// Starts a task on the interface thread. It runs up to its first wait straight away.
pub fn spawn(f: impl Future<Output = ()> + 'static) {
    let id = next();
    TASKS.with(|m| m.borrow_mut().insert(id, Some(Box::pin(f))));
    poll(id);
}

/// A value that arrives later, once, on this thread.
pub struct Later<T>(Rc<RefCell<Slot<T>>>);
struct Slot<T> { value: Option<T>, gone: bool, waker: Option<Waker> }
pub struct Give<T>(Rc<RefCell<Slot<T>>>);
pub fn later<T>() -> (Give<T>, Later<T>) {
    let s = Rc::new(RefCell::new(Slot { value: None, gone: false, waker: None }));
    (Give(s.clone()), Later(s))
}
impl<T> Give<T> {
    pub fn give(self, v: T) { self.0.borrow_mut().value = Some(v); }
}
impl<T> Drop for Give<T> {
    fn drop(&mut self) { let w = { let mut s = self.0.borrow_mut(); s.gone = true; s.waker.take() }; if let Some(w) = w { w.wake() } }
}
/// None if whoever promised the value went away without giving it.
impl<T> Future for Later<T> {
    type Output = Option<T>;
    fn poll(self: Pin<&mut Self>, c: &mut Context<'_>) -> Poll<Option<T>> {
        let mut s = self.0.borrow_mut();
        if let Some(v) = s.value.take() { return Poll::Ready(Some(v)) }
        if s.gone { return Poll::Ready(None) }
        s.waker = Some(c.waker().clone()); Poll::Pending
    }
}

pub async fn sleep(ms: u32) { let (g, l) = later(); after(ms, move || g.give(())); l.await; }

/// The value, or None if it takes longer than `ms`.
pub async fn within<T: 'static>(ms: u32, f: impl Future<Output = T> + 'static) -> Option<T> {
    let (g, l) = later(); let give = Rc::new(RefCell::new(Some(g)));
    let late = give.clone(); let t = after(ms, move || { late.borrow_mut().take(); });
    spawn(async move { let v = f.await; if let Some(g) = give.borrow_mut().take() { g.give(v) } t.cancel(); });
    l.await
}

/// Runs slow work on another thread and waits for its answer without blocking the window.
pub async fn background<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    struct Shared<T> { value: Option<T>, waker: Option<Waker>, done: bool }
    struct Wait<T>(Arc<Mutex<Shared<T>>>);
    impl<T> Future for Wait<T> {
        type Output = Option<T>;
        fn poll(self: Pin<&mut Self>, c: &mut Context<'_>) -> Poll<Option<T>> {
            let mut s = self.0.lock().unwrap();
            if s.done { return Poll::Ready(s.value.take()) }
            s.waker = Some(c.waker().clone()); Poll::Pending
        }
    }
    let s = Arc::new(Mutex::new(Shared { value: None, waker: None, done: false })); let t = s.clone();
    let started = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || {
        let v = f(); let w = { let mut s = t.lock().unwrap(); s.value = Some(v); s.done = true; s.waker.take() };
        if let Some(w) = w { w.wake() }
    });
    if started.is_err() { return None }
    Wait(s).await
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A task that's told to carry on while it is still running, as happens when Windows delivers messages in the middle of it.
    struct Twice(Rc<Cell<u32>>, u64);
    impl Future for Twice {
        type Output = ();
        fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> { let n = self.0.get() + 1; self.0.set(n); if n == 1 { super::poll(self.1); Poll::Pending } else { Poll::Ready(()) } }
    }
    #[test] fn news_during_a_task_is_not_lost() {
        let n = Rc::new(Cell::new(0)); let id = NEXT.with(Cell::get); spawn(Twice(n.clone(), id)); assert_eq!(n.get(), 1); drain(); assert_eq!(n.get(), 2);
        assert!(TASKS.with(|t| t.borrow().is_empty()));
    }
}

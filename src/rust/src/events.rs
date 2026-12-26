//! Tells the rest of the program that something changed. Delivery waits for the current event to finish.
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq)]
pub enum Event { Setting(String), Bookmarks, Downloads, Theme, EngineLost }

type Listener = Rc<dyn Fn(&Event)>;
thread_local! { static LISTENERS: RefCell<Vec<(u64, Listener)>> = const { RefCell::new(Vec::new()) }; static N: std::cell::Cell<u64> = const { std::cell::Cell::new(0) }; }

pub fn listen(f: impl Fn(&Event) + 'static) -> u64 {
    let id = N.with(|n| { n.set(n.get() + 1); n.get() });
    LISTENERS.with(|l| l.borrow_mut().push((id, Rc::new(f)))); id
}
pub fn fire(e: Event) {
    crate::exec::post(move || { let all: Vec<_> = LISTENERS.with(|l| l.borrow().iter().map(|x| x.1.clone()).collect()); for f in all { f(&e) } });
}

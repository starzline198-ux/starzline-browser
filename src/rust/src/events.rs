//! Tells the rest of the program that something changed. Delivery waits for the current event to finish.
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq)]
pub enum Event { Setting(String), Bookmarks, Downloads, Theme, EngineLost, Update }

type Listener = Rc<dyn Fn(&Event)>;
thread_local! { static LISTENERS: RefCell<Vec<Listener>> = const { RefCell::new(Vec::new()) }; }

pub fn listen(f: impl Fn(&Event) + 'static) { LISTENERS.with(|l| l.borrow_mut().push(Rc::new(f))) }
pub fn fire(e: Event) { crate::exec::post(move || { let all = LISTENERS.with(|l| l.borrow().clone()); for f in all { f(&e) } }) }

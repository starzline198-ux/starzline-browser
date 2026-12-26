//! Shorthand for the engine's COM objects.
use windows::core::{BOOL, HSTRING, PWSTR, Result};

/// Reads one value. If the engine refuses (a closing tab, say), the answer is the type's empty value.
pub fn get<T: Default>(f: impl FnOnce(*mut T) -> Result<()>) -> T { let mut v = T::default(); let _ = f(&mut v); v }
pub fn yes(f: impl FnOnce(*mut BOOL) -> Result<()>) -> bool { get(f).as_bool() }
pub fn text(f: impl FnOnce(*mut PWSTR) -> Result<()>) -> String { let mut p = PWSTR::null(); if f(&mut p).is_err() { return String::new() } webview2_com::take_pwstr(p) }
pub fn h(s: &str) -> HSTRING { HSTRING::from(s) }

/// Starts one of the engine's slow calls and waits for its answer. The first form is for calls that answer with a value, the second for those that only say whether it worked.
#[macro_export]
macro_rules! ask {
    ($handler:ident, |$cb:ident| $call:expr) => {{
        let (give, later) = $crate::exec::later(); let $cb = webview2_com::$handler::create(Box::new(move |r, v| { give.give(r.map(|_| v)); Ok(()) }));
        match unsafe { $call } { Ok(()) => later.await.unwrap_or_else(|| Err(windows::Win32::Foundation::E_ABORT.into())), Err(e) => Err(e) }
    }};
    (done $handler:ident, |$cb:ident| $call:expr) => {{
        let (give, later) = $crate::exec::later(); let $cb = webview2_com::$handler::create(Box::new(move |r| { give.give(r); Ok(()) }));
        match unsafe { $call } { Ok(()) => later.await.unwrap_or_else(|| Err(windows::Win32::Foundation::E_ABORT.into())), Err(e) => Err(e) }
    }};
}

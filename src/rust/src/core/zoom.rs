//! How large each site is shown. Every site keeps its own size, as in Chrome. Private windows remember theirs only until Starzline closes.
use super::{omnibox, settings};
use crate::events::{Event, fire};
use std::cell::RefCell;
use std::collections::BTreeMap;

const STEPS: [f64; 17] = [0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 5.0];
thread_local! { static PRIVATE: RefCell<BTreeMap<String, f64>> = RefCell::default(); }

/// Starzline's own pages share one size.
fn key(url: &str) -> String { if url.starts_with("starzline://") { "starzline".into() } else { omnibox::host_of(url) } }
pub fn usual() -> f64 { settings::cur().page_zoom }
pub fn of(url: &str, private: bool) -> f64 {
    let k = key(url); if private && let Some(z) = PRIVATE.with(|p| p.borrow().get(&k).copied()) { return z } let s = settings::cur(); s.zoom.get(&k).copied().unwrap_or(s.page_zoom).clamp(0.25, 5.0)
}
pub fn save(url: &str, private: bool, z: f64) {
    let (k, z) = (key(url), (z.clamp(0.25, 5.0) * 100.0).round() / 100.0); if k.is_empty() { return } if private { PRIVATE.with(|p| p.borrow_mut().insert(k, z)); return fire(Event::Setting("zoom".into())) }
    let plain = (z - usual()).abs() < 0.005; { let mut s = settings::edit(); if plain { s.zoom.remove(&k); } else { s.zoom.insert(k, z); } } settings::touch("zoom")
}
pub fn next(now: f64, up: bool) -> f64 { if up { STEPS.iter().copied().find(|s| *s > now + 0.005).unwrap_or(5.0) } else { STEPS.iter().rev().copied().find(|s| *s < now - 0.005).unwrap_or(0.25) } }
pub fn forget() { settings::edit().zoom.clear(); settings::touch("zoom") }

#[cfg(test)]
mod tests { #[test] fn steps_like_chrome() { assert_eq!(super::next(1.0, true), 1.1); assert_eq!(super::next(1.1, false), 1.0); assert_eq!(super::next(1.2, true), 1.25); assert_eq!(super::next(5.0, true), 5.0); assert_eq!(super::next(0.25, false), 0.25); assert_eq!(super::key("https://a.example.com/x"), "a.example.com"); } }

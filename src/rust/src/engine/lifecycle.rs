//! Puts background tabs to sleep in two steps.
//!   1. Freeze: scripts stop and Windows may reclaim the page's memory. Coming back is instant.
//!   2. Suspend: the page's process is released. Coming back reloads the page where you left it.
//! The timer only runs while there is something that could be put to sleep.
use super::{measure, tab::State};
use crate::core::settings;
use crate::{app, exec, memory};
use std::cell::Cell;
use std::time::{Duration, Instant};

thread_local! { static ON: Cell<bool> = const { Cell::new(false) }; static SAMPLED: Cell<Option<Instant>> = const { Cell::new(None) }; }
pub fn wake() { if !ON.get() && app::all_tabs().iter().any(|t| t.awake() && !t.is_shown()) { ON.set(true); next() } }
fn next() { exec::after(10_000, || exec::spawn(async { if tick().await { next() } else { ON.set(false) } })); }

/// How many of the tabs you left last keep their full time when many are open.
const RECENT: usize = 5;

async fn tick() -> bool {
    let mut l: Vec<_> = app::all_tabs().into_iter().filter(|t| t.awake() && !t.is_shown()).collect(); if l.is_empty() { return false } l.sort_by_key(|t| t.last_active.get());
    let (max, sleeps, freezes, minutes) = { let s = settings::cur(); (s.memory_mode == "maximum", s.suspend_enabled, s.freeze_enabled, s.suspend_minutes as f64) }; let (total, free) = memory::system(); let tight = (free as f64) < total as f64 * 0.12; // Windows is close to paging
    let freeze_after = Duration::from_secs(if max { 15 } else { 60 }); let mut minutes = if max { minutes.min(2.0) } else { minutes }; if tight { minutes = minutes.min(1.0) } let suspend_after = Duration::from_secs_f64(minutes.max(0.0) * 60.0);
    // with many tabs open, the ones left longest ago are unlikely to be wanted soon. Someone who chose a longer time than usual gets it for all of them
    let old = if minutes <= 5.0 { l.len().saturating_sub(RECENT) } else { 0 };
    for (n, t) in l.into_iter().enumerate() {
        let suspend_after = if n < old { suspend_after.min(Duration::from_secs(120)) } else { suspend_after };
        // folding a group puts its tabs away, so they needn't wait as long as ones that may be looked at again in a moment
        let (freeze_after, suspend_after) = if t.folded() { (freeze_after.min(Duration::from_secs(15)), suspend_after.min(Duration::from_secs(60))) } else { (freeze_after, suspend_after) };
        let idle = t.last_active.get().elapsed(); if sleeps && idle >= suspend_after && t.suspend(false, false).await { continue } if freezes && idle >= freeze_after && t.state.get() == State::Live { t.freeze().await; } }
    if SAMPLED.get().is_none_or(|t| t.elapsed() > Duration::from_secs(60)) { SAMPLED.set(Some(Instant::now())); measure::measure(true).await; } true
}
pub async fn suspend_all() -> usize { let mut n = 0; for t in app::all_tabs() { if t.awake() && !t.is_shown() && t.suspend(false, false).await { n += 1 } } n }

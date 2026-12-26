//! Tells windows when to draw the next frame of something that's moving, in step with the screen.
use std::sync::mpsc::{Sender, channel};
use std::sync::OnceLock;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_USER};

pub const FRAME: u32 = WM_USER + 77;
static ASK: OnceLock<Sender<isize>> = OnceLock::new();

/// Sends the window one FRAME message when the screen has finished showing the current picture. The thread sleeps while nothing moves.
pub fn next(h: HWND) {
    let ask = ASK.get_or_init(|| {
        let (give, take) = channel::<isize>();
        std::thread::spawn(move || while let Ok(first) = take.recv() {
            let began = std::time::Instant::now(); if unsafe { DwmFlush() }.is_err() || began.elapsed().as_micros() < 200 { std::thread::sleep(std::time::Duration::from_millis(8)) }
            let mut all = vec![first]; while let Ok(h) = take.try_recv() { if !all.contains(&h) { all.push(h) } } for h in all { let _ = unsafe { PostMessageW(Some(HWND(h as *mut _)), FRAME, WPARAM(0), LPARAM(0)) }; }
        }); give
    }); let _ = ask.send(h.0 as isize);
}

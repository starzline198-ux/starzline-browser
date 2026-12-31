//! A page's address as a QR code, for opening it on a phone. The code is made here, so the address goes nowhere else.
use super::gfx::{Rect, font};
use super::popup::Place;
use super::theme::Color;
use super::window::Window;
use crate::core::omnibox;
use qrcodegen::{QrCode, QrCodeEcc};
use std::rc::Rc;

/// Past this many letters the squares get too small for a phone to read off a screen.
const MOST: usize = 900;
/// A longer address gets a plainer code, which keeps its squares larger.
pub fn code(url: &str) -> Option<QrCode> { if url.len() > MOST { return None } QrCode::encode_text(url, if url.len() > 220 { QrCodeEcc::Low } else { QrCodeEcc::Medium }).ok() }
/// Whether only this PC, or this network, knows the address.
fn at_home(host: &str) -> bool { host == "localhost" || host.ends_with(".localhost") || host.starts_with("127.") || host == "[::1]" }

impl Window {
    pub fn show_phone(self: &Rc<Self>, url: &str) {
        if !omnibox::is_web_url(url) { return self.toast("Only web pages can be sent to a phone.") }
        let Some(q) = code(url) else { return self.toast("This address is too long for a QR code. Copy it instead.") }; let (url, host) = (url.to_string(), omnibox::host_of(url)); let home = at_home(&host);
        let Some(p) = self.panel("address", Place::Right, move |ui, w| {
            const WIDE: f32 = 292.0; let p = ui.p; let title = "Open on your phone"; ui.line(title, Rect::new(18.0, 14.0, WIDE - 36.0, 22.0), font(14.0).bold(), p.text); ui.note(title, Rect::new(18.0, 14.0, WIDE - 36.0, 22.0));
            // white with a wide edge in every theme, because that's what cameras look for; each square is a whole number of pixels, so none are blurred
            let card = Rect::new(18.0, 44.0, WIDE - 36.0, WIDE - 36.0); ui.pen.fill(card, 10.0, Color::of((255, 255, 255))); let n = q.size(); let k = w.surface().scale(); let one = ((card.w * k / (n + 8) as f32).floor()).max(1.0) / k; let whole = |v: f32| (v * k).round() / k; let (x0, y0) = (whole(card.x + (card.w - one * n as f32) / 2.0), whole(card.y + (card.h - one * n as f32) / 2.0));
            for y in 0..n { let mut x = 0; while x < n { let from = x; while x < n && q.get_module(x, y) { x += 1 } if x > from { ui.pen.fill(Rect::new(x0 + from as f32 * one, y0 + y as f32 * one, (x - from) as f32 * one, one), 0.0, Color::of((0, 0, 0))) } x += 1 } }
            ui.note(&format!("QR code for {host}"), card); let mut y = card.bottom() + 12.0; ui.line(&omnibox::display(&url), Rect::new(18.0, y, WIDE - 36.0, 18.0), font(12.5), p.text); y += 22.0;
            y += ui.para(if home { "This address only works on this PC, so a phone won't be able to open it." } else { "Point your phone's camera at the code. The address isn't sent anywhere." }, 18.0, y, WIDE - 36.0, font(12.0).line(17.0), p.text2) ;
            ui.want(WIDE, y + 16.0)
        }) else { return }; p.show(); self.borrow_keys(Some(p))
    }
}

#[cfg(test)]
mod tests { #[test] fn makes_codes_a_phone_can_read() { assert_eq!(super::code("https://example.com/").unwrap().size(), 25); assert!(super::code(&format!("https://example.com/{}", "a".repeat(700))).unwrap().size() <= 97); assert!(super::code(&format!("https://example.com/{}", "a".repeat(2000))).is_none()); assert!(super::at_home("127.0.0.1") && !super::at_home("example.com")); } }

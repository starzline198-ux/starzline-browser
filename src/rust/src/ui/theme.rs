//! Colours. Dark is a true, neutral black; Dark blue is the original twilight look. Each accent is named after, and coloured like, a real star.
//! The same values are handed to the web pages so both halves of the interface match.
use crate::core::{favicons::Picture, settings};
use crate::events::{Event, fire, listen};
use std::cell::Cell;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::w;

pub type Rgb = (u8, u8, u8);
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Color { pub r: f32, pub g: f32, pub b: f32, pub a: f32 }
impl Color {
    pub fn of((r, g, b): Rgb) -> Self { Self { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 } }
    pub fn fade(self, k: f32) -> Self { Self { a: self.a * k, ..self } }
    pub fn mix(self, o: Self, k: f32) -> Self { let m = |a: f32, b: f32| a + (b - a) * k; Self { r: m(self.r, o.r), g: m(self.g, o.g), b: m(self.b, o.b), a: m(self.a, o.a) } }
    pub fn d2d(self) -> D2D1_COLOR_F { D2D1_COLOR_F { r: self.r, g: self.g, b: self.b, a: self.a } }
    pub fn rgb(self) -> Rgb { ((self.r * 255.0).round() as u8, (self.g * 255.0).round() as u8, (self.b * 255.0).round() as u8) }
    /// The way Windows itself writes colours.
    pub fn colorref(self) -> u32 { let (r, g, b) = self.rgb(); r as u32 | (g as u32) << 8 | (b as u32) << 16 }
}
const fn hex(v: u32) -> Rgb { ((v >> 16) as u8, (v >> 8) as u8, v as u8) }

#[derive(Clone, Copy)]
pub struct Palette { pub dark: bool, pub frame: Color, pub surface: Color, pub field: Color, pub raised: Color, pub line: Color, pub text: Color, pub text2: Color, pub accent: Color, pub on_accent: Color, pub accent_text: Color, pub hover: Color, pub press: Color, pub danger: Color }
//                          frame     surface   field     raised    line      text      text2
const DARK: [u32; 7] =    [0x000000, 0x1A1A1A, 0x0A0A0A, 0x1C1C1C, 0x303030, 0xF2F2F2, 0xA6A6A6];
const BLUE: [u32; 7] =    [0x141A2B, 0x20283F, 0x2C3552, 0x273049, 0x38435F, 0xEDF0FA, 0xA6B0CE];
const LIGHT: [u32; 7] =   [0xD3DBEC, 0xF8F9FD, 0xE8ECF6, 0xFFFFFF, 0xD2D9E8, 0x1A2238, 0x56607C];
const PRIVATE: [u32; 7] = [0x1C152F, 0x2A2144, 0x392E5A, 0x332950, 0x4B3F70, 0xF2EDFF, 0xB9ACDC];
/// Name, dark accent, light accent, text on the light accent, accent used as text on light.
const ACCENTS: &[(&str, [u32; 4])] = &[
    ("capella", [0xF2C85B, 0xE0A21B, 0x1A2238, 0x7A5600]), ("arcturus", [0xF4A661, 0xE07F2A, 0x1A2238, 0x944B08]), ("antares", [0xF28B7B, 0xD2503D, 0xFFFFFF, 0xA93A29]), ("spica", [0xB9ABFF, 0x6F58DB, 0xFFFFFF, 0x5A44C4]),
    ("rigel", [0x8FB2FF, 0x3565D6, 0xFFFFFF, 0x2A54B8]), ("vega", [0x9CDCF2, 0x1E7FA8, 0xFFFFFF, 0x166384]), ("sirius", [0xE6EBF8, 0x3A4668, 0xFFFFFF, 0x3A4668]),
];

thread_local! { static DARK_NOW: Cell<bool> = const { Cell::new(true) }; }
pub fn is_dark() -> bool { DARK_NOW.get() }
/// What the pages call the look in use.
pub fn look() -> &'static str { if !is_dark() { "light" } else if settings::cur().theme == "blue" { "blue" } else { "dark" } }
fn system_dark() -> bool {
    let (mut v, mut n) = (1u32, 4u32);
    unsafe { let _ = RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some((&raw mut v).cast()), Some(&mut n)); } v == 0
}
fn wanted() -> bool { match settings::cur().theme.as_str() { "dark" | "blue" => true, "light" => false, _ => system_dark() } }
pub fn init() { DARK_NOW.set(wanted()); listen(|e| if let Event::Setting(k) = e && (k == "theme" || k == "accent") { DARK_NOW.set(wanted()); fire(Event::Theme) }); }
/// Windows says one of its own settings changed.
pub fn system_changed() { if wanted() != is_dark() { DARK_NOW.set(wanted()); fire(Event::Theme) } }

fn base(private: bool) -> &'static [u32; 7] { if private { &PRIVATE } else { match look() { "light" => &LIGHT, "blue" => &BLUE, _ => &DARK } } }
fn accents() -> [u32; 4] { let s = settings::cur(); ACCENTS.iter().find(|a| a.0 == s.accent).unwrap_or(&ACCENTS[0]).1 }
/// Accent, text on the accent, and accent used as text.
fn accent_set(private: bool) -> (u32, u32, u32) { let a = accents(); if private { (0xC9B6FF, 0x141A2B, 0xC9B6FF) } else if is_dark() { (a[0], if look() == "blue" { 0x141A2B } else { 0x141414 }, a[0]) } else { (a[1], a[2], a[3]) } }
pub fn accent_hex(private: bool) -> [String; 3] { let (a, b, c) = accent_set(private); [a, b, c].map(|v| format!("#{v:06X}")) }
/// A tab group's colour, and the colour of words on it.
pub fn group_colour(name: &str, dark: bool) -> (Color, Color) {
    let (d, l) = match name { "blue" => (0x8AB4F8, 0x1A66D6), "red" => (0xF28B82, 0xC9301F), "yellow" => (0xFDD663, 0xF2B91D), "green" => (0x81C995, 0x1B7F38), "pink" => (0xFF8BCB, 0xC2187A), "purple" => (0xC58AF9, 0x8A31DB), "cyan" => (0x78D9EC, 0x00727A), "orange" => (0xFCAD70, 0xBF5A0B), _ => (0xB4B9C0, 0x5F6368) };
    (Color::of(hex(if dark { d } else { l })), Color::of(hex(if dark || name == "yellow" { 0x141414 } else { 0xFFFFFF })))
}
pub fn page_background(private: bool) -> Rgb { hex(base(private)[1]) }

pub fn palette(private: bool) -> Palette {
    let c = |v: u32| Color::of(hex(v)); let b = base(private); let dark = private || is_dark(); let (a, on, at) = accent_set(private); let ink = if dark { c(0xFFFFFF) } else { c(0x1A2238) }; let k = |x: f32| ink.fade(x / 255.0);
    Palette { dark, frame: c(b[0]), surface: c(b[1]), field: c(b[2]), raised: c(b[3]), line: c(b[4]), text: c(b[5]), text2: c(b[6]), accent: c(a), on_accent: c(on), accent_text: c(at), hover: k(if dark { 22.0 } else { 18.0 }), press: k(if dark { 38.0 } else { 32.0 }), danger: c(if dark { 0xFF9A8C } else { 0xB3261E }) }
}

/// The main colour of a site's icon, or None when it's black, white or grey.
pub fn dominant(p: &Picture) -> Option<Color> {
    let mut sum = [[0f32; 4]; 12]; let mut seen = 0f32;
    for px in p.bgra.chunks_exact(4) {
        if px[3] < 128 { continue } seen += 1.0; let k = 255.0 / px[3] as f32; let (b, g, r) = (px[0] as f32 * k, px[1] as f32 * k, px[2] as f32 * k); let (max, min) = (r.max(g).max(b), r.min(g).min(b)); let d = max - min; if max < 45.0 || d / max.max(1.0) < 0.25 { continue }
        let hue = if max == r { ((g - b) / d + 6.0) % 6.0 } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 }; let s = &mut sum[((hue * 2.0) as usize).min(11)]; let w = d / 255.0; for (i, v) in [w, r * w, g * w, b * w].into_iter().enumerate() { s[i] += v }
    }
    let all: f32 = sum.iter().map(|s| s[0]).sum(); let best = sum.iter().max_by(|a, b| a[0].total_cmp(&b[0]))?; if all < seen * 0.04 || best[0] == 0.0 { return None }
    Some(Color::of(((best[1] / best[0]) as u8, (best[2] / best[0]) as u8, (best[3] / best[0]) as u8)))
}
/// Whether an icon is so dark that it would vanish on a dark tab.
pub fn is_murky(p: &Picture) -> bool {
    let (mut n, mut light) = (0u32, 0u32); for px in p.bgra.chunks_exact(4) { if px[3] > 100 { n += 1; if px[..3].iter().any(|c| *c as u32 * 255 / px[3] as u32 > 95) { light += 1 } } } n > 0 && light * 12 < n
}

//! Drawing, with Windows' own Direct2D and DirectWrite. Everything is measured in the same units at every screen scale.
use super::icondata;
use super::theme::{Color, Palette};
use crate::core::favicons::Picture;
use std::cell::RefCell;
use std::collections::HashMap;
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, RECT};
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::core::{HSTRING, Interface, PCWSTR, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self { Self { x, y, w, h } }
    pub fn right(&self) -> f32 { self.x + self.w }
    pub fn bottom(&self) -> f32 { self.y + self.h }
    pub fn has(&self, x: f32, y: f32) -> bool { x >= self.x && y >= self.y && x < self.right() && y < self.bottom() }
    pub fn inset(&self, d: f32) -> Self { Self::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d) }
    /// A box of this size in the middle.
    pub fn center(&self, w: f32, h: f32) -> Self { Self::new(self.x + (self.w - w) / 2.0, self.y + (self.h - h) / 2.0, w, h) }
    fn d2d(&self) -> D2D_RECT_F { D2D_RECT_F { left: self.x, top: self.y, right: self.right(), bottom: self.bottom() } }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align { Left, Center }
#[derive(Clone, Copy)]
pub struct Font { pub size: f32, pub bold: bool, /// Height of a line, or 0 for the font's own.
    pub line: f32 }
pub const fn font(size: f32) -> Font { Font { size, bold: false, line: 0.0 } }
impl Font { pub const fn bold(self) -> Self { Self { bold: true, ..self } } pub const fn line(self, line: f32) -> Self { Self { line, ..self } } }

struct Shared { d2d: ID2D1Factory, dw: IDWriteFactory, family: HSTRING, /** Our own typeface, or None when Windows wouldn't take it and its own is used. */ faces: Option<IDWriteFontCollection>, round: ID2D1StrokeStyle, icons: RefCell<HashMap<&'static str, ID2D1PathGeometry>> }
thread_local! { static SHARED: &'static Shared = Box::leak(Box::new(start().expect("Windows can draw"))); }
fn shared() -> &'static Shared { SHARED.with(|s| *s) }
fn start() -> Result<Shared> { unsafe {
    let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?; let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
    let mut fonts = None; dw.GetSystemFontCollection(&mut fonts, false)?; let (mut i, mut there) = (0, false.into()); if let Some(f) = &fonts { f.FindFamilyName(w!("Segoe UI Variable Text"), &mut i, &mut there)? }
    let own = own_font(&dw).map_err(|e| crate::core::paths::log(format!("The typeface: {e}"))).ok();
    let round = d2d.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 10.0, ..Default::default() }, None)?;
    Ok(Shared { d2d, dw, family: (if own.is_some() { "Figtree" } else if there.as_bool() { "Segoe UI Variable Text" } else { "Segoe UI" }).into(), faces: own, round, icons: Default::default() })
} }
/// Figtree travels inside the program: DirectWrite gets it for what we draw, and GDI for the text boxes Windows draws. It's only ever loaded for us, never installed.
fn own_font(dw: &IDWriteFactory) -> Result<IDWriteFontCollection> { unsafe {
    let five: IDWriteFactory5 = dw.cast()?; let loader = five.CreateInMemoryFontFileLoader()?; dw.RegisterFontFileLoader(&loader)?; let set = five.CreateFontSetBuilder()?;
    for n in ["/figtree-400.ttf", "/figtree-600.ttf"] {
        let b = crate::engine::pages::file(n).ok_or(windows::core::Error::empty())?; set.AddFontFile(&loader.CreateInMemoryFontFileReference(dw, b.as_ptr().cast(), b.len() as u32, None)?)?;
        let n = 0u32; if AddFontMemResourceEx(b.as_ptr().cast(), b.len() as u32, None, &n).is_invalid() { return Err(windows::core::Error::from_thread()) }
    }
    five.CreateFontCollectionFromFontSet(&set.CreateFontSet()?)?.cast()
} }
pub fn family() -> &'static HSTRING { &shared().family }

/// Text laid out and ready to draw or measure.
#[derive(Clone)]
pub struct Text(pub IDWriteTextLayout);
pub fn layout(s: &str, f: Font, width: f32, wrap: bool, align: Align) -> Text { unsafe {
    let g = shared(); let t: Vec<u16> = s.encode_utf16().collect(); let weight = if f.bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
    let fmt = g.dw.CreateTextFormat(&g.family, g.faces.as_ref(), weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, f.size, w!("")).expect("a text format");
    let _ = fmt.SetWordWrapping(if wrap { DWRITE_WORD_WRAPPING_EMERGENCY_BREAK } else { DWRITE_WORD_WRAPPING_NO_WRAP }); let _ = fmt.SetTextAlignment(match align { Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING, Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER });
    if f.line > 0.0 { let _ = fmt.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, f.line, f.line * 0.72); }
    if !wrap && let Ok(dots) = g.dw.CreateEllipsisTrimmingSign(&fmt) { let _ = fmt.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots); }
    Text(g.dw.CreateTextLayout(&t, &fmt, width.max(0.0), 10000.0).expect("a text layout"))
} }
impl Text {
    pub fn size(&self) -> (f32, f32) { let mut m = DWRITE_TEXT_METRICS::default(); let _ = unsafe { self.0.GetMetrics(&mut m) }; (m.widthIncludingTrailingWhitespace.min(m.layoutWidth.max(1.0)).ceil(), m.height.ceil()) }
    pub fn embolden(&self, at: u32, len: u32) { let _ = unsafe { self.0.SetFontWeight(DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_RANGE { startPosition: at, length: len }) }; }
    /// A book-like face for greetings. Every copy of Windows has it.
    pub fn serif(&self, len: u32) { let _ = unsafe { self.0.SetFontFamilyName(w!("Georgia"), DWRITE_TEXT_RANGE { startPosition: 0, length: len }) }; self.windows_own(0, len); }
    /// Looks for these letters' face among Windows' own instead of ours.
    fn windows_own(&self, at: u32, len: u32) { let _ = unsafe { self.0.SetFontCollection(None, DWRITE_TEXT_RANGE { startPosition: at, length: len }) }; }
    pub fn mono(&self, at: u32, len: u32) { let _ = unsafe { self.0.SetFontFamilyName(w!("Consolas"), DWRITE_TEXT_RANGE { startPosition: at, length: len }) }; self.windows_own(at, len); }
    /// Where a run of characters ends up, one box per line.
    /// The place in the text nearest a point, counted the way Windows counts.
    pub fn place(&self, x: f32, y: f32) -> u32 { let (mut after, mut inside, mut m) = (false.into(), false.into(), DWRITE_HIT_TEST_METRICS::default()); let _ = unsafe { self.0.HitTestPoint(x, y, &mut after, &mut inside, &mut m) }; m.textPosition + if windows::core::BOOL::as_bool(after) { m.length } else { 0 } }
    pub fn again(&self) -> Self { Self(self.0.clone()) }
    pub fn boxes(&self, at: u32, len: u32) -> Vec<Rect> { unsafe { let mut n = 0; let _ = self.0.HitTestTextRange(at, len, 0.0, 0.0, None, &mut n); let mut m = vec![DWRITE_HIT_TEST_METRICS::default(); n as usize]; if self.0.HitTestTextRange(at, len, 0.0, 0.0, Some(&mut m), &mut n).is_err() { return vec![] } m.iter().map(|m| Rect::new(m.left, m.top, m.width, m.height)).collect() } }
}
/// Width and height of one line of text.
pub fn measure(s: &str, f: Font) -> (f32, f32) { layout(s, f, 10000.0, false, Align::Left).size() }

/// Turns the path language of SVG files into a shape. Only what our icons use.
fn parse(path: &str) -> Result<ID2D1PathGeometry> { unsafe {
    let g = shared().d2d.CreatePathGeometry()?; let s = g.Open()?; let b = path.as_bytes(); let mut i = 0; let (mut x, mut y, mut sx, mut sy) = (0f32, 0f32, 0f32, 0f32); let (mut cx, mut cy) = (0f32, 0f32); let mut open = false; let mut cmd = b'M';
    let num = |i: &mut usize| -> f32 {
        while *i < b.len() && (b[*i] == b' ' || b[*i] == b',') { *i += 1 } let from = *i; if *i < b.len() && (b[*i] == b'-' || b[*i] == b'+') { *i += 1 } let mut dot = false;
        while *i < b.len() && (b[*i].is_ascii_digit() || b[*i] == b'.' && !dot) { dot |= b[*i] == b'.'; *i += 1 } if *i == from { *i += 1; return 0.0 } path[from..*i].parse().unwrap_or(0.0)
    };
    let p = |x: f32, y: f32| Vector2 { X: x, Y: y };
    loop {
        while i < b.len() && (b[i] == b' ' || b[i] == b',') { i += 1 } if i >= b.len() { break } let same = !b[i].is_ascii_alphabetic(); if !same { cmd = b[i]; i += 1 }
        let rel = cmd.is_ascii_lowercase(); let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) }; let was = (cx, cy); (cx, cy) = (f32::NAN, 0.0);
        match cmd.to_ascii_uppercase() {
            b'M' => { x = ox + num(&mut i); y = oy + num(&mut i); if open { s.EndFigure(D2D1_FIGURE_END_OPEN) } s.BeginFigure(p(x, y), D2D1_FIGURE_BEGIN_FILLED); open = true; (sx, sy) = (x, y); cmd = if rel { b'l' } else { b'L' } }
            b'Z' => { if open { s.EndFigure(D2D1_FIGURE_END_CLOSED); open = false } (x, y) = (sx, sy) }
            c => {
                if !open { s.BeginFigure(p(x, y), D2D1_FIGURE_BEGIN_FILLED); open = true; (sx, sy) = (x, y) }
                match c {
                    b'L' => { x = ox + num(&mut i); y = oy + num(&mut i); s.AddLine(p(x, y)) }
                    b'H' => { x = ox + num(&mut i); s.AddLine(p(x, y)) }
                    b'V' => { y = oy + num(&mut i); s.AddLine(p(x, y)) }
                    b'C' | b'S' => {
                        let (ax, ay) = if c == b'C' { (ox + num(&mut i), oy + num(&mut i)) } else if was.0.is_nan() { (x, y) } else { (2.0 * x - was.0, 2.0 * y - was.1) };
                        let (bx, by) = (ox + num(&mut i), oy + num(&mut i)); x = ox + num(&mut i); y = oy + num(&mut i); (cx, cy) = (bx, by); s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: p(ax, ay), point2: p(bx, by), point3: p(x, y) })
                    }
                    b'Q' => { let (ax, ay) = (ox + num(&mut i), oy + num(&mut i)); x = ox + num(&mut i); y = oy + num(&mut i); s.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: p(ax, ay), point2: p(x, y) }) }
                    b'A' => {
                        let (rx, ry, turn) = (num(&mut i), num(&mut i), num(&mut i));
                        // the two flags may be written with nothing between them, so each is one character
                        let mut flag = || { while i < b.len() && (b[i] == b' ' || b[i] == b',') { i += 1 } let v = i < b.len() && b[i] == b'1'; i += 1; v }; let (large, sweep) = (flag(), flag());
                        x = ox + num(&mut i); y = oy + num(&mut i);
                        s.AddArc(&D2D1_ARC_SEGMENT { point: p(x, y), size: D2D_SIZE_F { width: rx, height: ry }, rotationAngle: turn, sweepDirection: if sweep { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE }, arcSize: if large { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL } })
                    }
                    _ => break,
                }
            }
        }
    }
    if open { s.EndFigure(D2D1_FIGURE_END_OPEN) } s.Close()?; Ok(g)
} }
fn shape(name: &'static str) -> Option<ID2D1PathGeometry> {
    if let Some(g) = shared().icons.borrow().get(name) { return Some(g.clone()) }
    let p = icondata::PATHS.iter().find(|p| p.0 == name)?.1; let g = parse(p).ok()?; shared().icons.borrow_mut().insert(name, g.clone()); Some(g)
}

/// Pixels in memory that a window is painted from.
struct Buffer { dc: HDC, bmp: HBITMAP, old: HGDIOBJ, w: i32, h: i32 }
impl Buffer { fn new(w: i32, h: i32) -> Option<Self> { unsafe {
    let dc = CreateCompatibleDC(None); let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut bits = std::ptr::null_mut(); let Ok(bmp) = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) else { let _ = DeleteDC(dc); return None }; let old = SelectObject(dc, bmp.into()); Some(Self { dc, bmp, old, w, h })
} } }
impl Drop for Buffer { fn drop(&mut self) { unsafe { SelectObject(self.dc, self.old); let _ = DeleteObject(self.bmp.into()); let _ = DeleteDC(self.dc); } } }

/// Somewhere to draw. One per window.
#[derive(Default)]
pub struct Canvas { buf: Option<Buffer>, rt: Option<ID2D1DCRenderTarget>, pub scale: f32 }
impl Canvas {
    /// Draws a frame of the given size in pixels. `f` gets a pen that works in screen-independent units.
    pub fn frame<T>(&mut self, w: i32, h: i32, dpi: u32, back: Color, f: impl FnOnce(&Pen) -> T) -> Option<T> { unsafe {
        let (w, h) = (w.max(1), h.max(1)); self.scale = dpi as f32 / 96.0; if self.buf.as_ref().is_none_or(|b| b.w != w || b.h != h) { self.buf = None; self.buf = Buffer::new(w, h) } let buf = self.buf.as_ref()?;
        if self.rt.is_none() { self.rt = shared().d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES { r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE }, ..Default::default() }).ok() } let rt = self.rt.clone()?;
        rt.BindDC(buf.dc, &RECT { left: 0, top: 0, right: w, bottom: h }).ok()?; rt.SetDpi(dpi as f32, dpi as f32); rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let t: ID2D1RenderTarget = rt.cast().ok()?; let brush = t.CreateSolidColorBrush(&back.d2d(), None).ok()?; t.BeginDraw(); t.SetTransform(&Matrix3x2::identity()); t.Clear(Some(&back.d2d())); let r = f(&Pen { rt: t.clone(), brush });
        if let Err(e) = t.EndDraw(None, None) && e.code() == D2DERR_RECREATE_TARGET { self.rt = None } Some(r)
    } }
    pub fn paint(&self, dc: HDC) { if let Some(b) = &self.buf { unsafe { let _ = BitBlt(dc, 0, 0, b.w, b.h, Some(b.dc), 0, 0, SRCCOPY); } } }
}

pub struct Pen { rt: ID2D1RenderTarget, brush: ID2D1SolidColorBrush }
impl Pen {
    fn ink(&self, c: Color) -> &ID2D1SolidColorBrush { unsafe { self.brush.SetColor(&c.d2d()) } &self.brush }
    pub fn fill(&self, r: Rect, radius: f32, c: Color) { unsafe { if radius <= 0.0 { self.rt.FillRectangle(&r.d2d(), self.ink(c)) } else { self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }, self.ink(c)) } } }
    pub fn outline(&self, r: Rect, radius: f32, width: f32, c: Color) { let r = r.inset(width / 2.0); unsafe { self.rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }, self.ink(c), width, None) } }
    pub fn dot(&self, x: f32, y: f32, r: f32, c: Color) { unsafe { self.rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: r, radiusY: r }, self.ink(c)) } }
    /// A soft shadow below a rounded box.
    pub fn shadow(&self, r: Rect, radius: f32) { for i in (1..=4).rev() { let d = i as f32 * 1.1; self.fill(Rect::new(r.x - d, r.y - d + 1.3, r.w + 2.0 * d, r.h + 2.0 * d), radius + d, Color { r: 0.0, g: 0.0, b: 0.0, a: 0.055 }) } }
    pub fn text(&self, x: f32, y: f32, t: &Text, c: Color) { unsafe { self.rt.DrawTextLayout(Vector2 { X: x, Y: y }, &t.0, self.ink(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) } }
    /// Draws text whose coloured parts are given as start, length and colour.
    pub fn rich(&self, x: f32, y: f32, t: &Text, c: Color, parts: &[(u32, u32, Color)]) { unsafe { for (at, len, c) in parts { if let Ok(b) = self.rt.CreateSolidColorBrush(&c.d2d(), None) { let _ = t.0.SetDrawingEffect(&b, DWRITE_TEXT_RANGE { startPosition: *at, length: *len }); } } self.text(x, y, t, c) } }
    fn at(&self, x: f32, y: f32, k: f32) { unsafe { self.rt.SetTransform(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: x, M32: y }) } }
    fn home(&self) { unsafe { self.rt.SetTransform(&Matrix3x2::identity()) } }
    /// An icon in a square box. The line stays about the same thickness at every size.
    pub fn icon(&self, name: &'static str, r: Rect, size: f32, c: Color) { self.icon_filled(name, r, size, c, None) }
    pub fn icon_filled(&self, name: &'static str, r: Rect, size: f32, c: Color, inside: Option<Color>) {
        let Some(g) = shape(name) else { return }; let b = r.center(size, size); self.at(b.x, b.y, size / 24.0);
        unsafe { if let Some(f) = inside { self.rt.FillGeometry(&g, self.ink(f), None) } self.rt.DrawGeometry(&g, self.ink(c), 1.75 * 24.0 / size * 0.86, &shared().round) } self.home()
    }
    /// An icon turned by some degrees around its middle.
    pub fn icon_turned(&self, name: &'static str, r: Rect, size: f32, c: Color, degrees: f32) {
        if degrees.abs() < 0.05 { return self.icon(name, r, size, c) } let Some(g) = shape(name) else { return }; let k = size / 24.0; let (s, o) = degrees.to_radians().sin_cos(); let (s, o) = (s * k, o * k); let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        unsafe { self.rt.SetTransform(&Matrix3x2 { M11: o, M12: s, M21: -s, M22: o, M31: x - 12.0 * o + 12.0 * s, M32: y - 12.0 * s - 12.0 * o }); self.rt.DrawGeometry(&g, self.ink(c), 1.75 * 24.0 / size * 0.86, &shared().round) } self.home()
    }
    /// The Starzline mark, or any other filled shape drawn in a 24 by 24 box.
    pub fn solid(&self, name: &'static str, r: Rect, size: f32, c: Color) { let Some(g) = shape(name) else { return }; let b = r.center(size, size); self.at(b.x, b.y, size / 24.0); unsafe { self.rt.FillGeometry(&g, self.ink(c), None) } self.home() }
    /// A one-off shape.
    pub fn path(&self, d: &str, c: Color, stroke: f32) { if let Ok(g) = parse(d) { unsafe { if stroke > 0.0 { self.rt.DrawGeometry(&g, self.ink(c), stroke, &shared().round) } else { self.rt.FillGeometry(&g, self.ink(c), None) } } } }
    pub fn shape_at(&self, d: &str, x: f32, y: f32, c: Color, stroke: f32) { self.at(x, y, 1.0); self.path(d, c, stroke); self.home() }
    pub fn picture(&self, p: &Picture, r: Rect, opacity: f32) { unsafe {
        let (mut k, mut y) = (96.0, 96.0); self.rt.GetDpi(&mut k, &mut y); let k = k / 96.0; let snap = |v: f32| (v * k).round() / k; let r = Rect::new(snap(r.x), snap(r.y), snap(r.w), snap(r.h)); // between two dots it would blur
        let props = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0 };
        if let Ok(b) = self.rt.CreateBitmap(D2D_SIZE_U { width: p.w, height: p.h }, Some(p.bgra.as_ptr().cast()), p.w * 4, &props) { self.rt.DrawBitmap(&b, Some(&r.d2d()), opacity, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None) }
    } }
    pub fn clip(&self, r: Rect) { unsafe { self.rt.PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_ALIASED) } }
    pub fn unclip(&self) { unsafe { self.rt.PopAxisAlignedClip() } }

    fn glow(&self, r: Rect, at: (f32, f32), reach: f32, a: Color, b: Color) { unsafe {
        let stop = |p, c: Color| D2D1_GRADIENT_STOP { position: p, color: c.d2d() }; let Ok(s) = self.rt.CreateGradientStopCollection(&[stop(0.0, a), stop(1.0, b)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
        let p = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: Vector2 { X: r.x + r.w * at.0, Y: r.y + r.h * at.1 }, gradientOriginOffset: Vector2::default(), radiusX: r.w * reach, radiusY: r.h * reach };
        if let Ok(g) = self.rt.CreateRadialGradientBrush(&p, None, &s) { self.rt.FillEllipse(&D2D1_ELLIPSE { point: Vector2 { X: r.x + r.w / 2.0, Y: r.y + r.h / 2.0 }, radiusX: r.w / 2.0, radiusY: r.h / 2.0 }, &g) }
    } }
    /// Orb: a lit sphere with two eyes. `t` is how long he has been thinking, in seconds, or None when he's still.
    pub fn orb(&self, r: Rect, p: &Palette, t: Option<f32>) {
        let s = r.w; let white = Color { r: 1.0, g: 1.0, b: 1.0, a: 0.59 }; let shade = Color { r: 0.08, g: 0.06, b: 0.16, a: 0.36 }; self.dot(r.x + s / 2.0, r.y + s / 2.0, s / 2.0, p.accent);
        // light from the upper left, shade at the lower right: enough to read as round at any size
        self.glow(r, (0.32, 0.24), 0.52, white, white.fade(0.0)); self.glow(r, (0.36, 0.3), 0.82, shade.fade(0.0), shade);
        let (mut look, mut lid) = (0.0, 1.0);
        if let Some(t) = t { let t = t % 2.4; let go = |from: f32, to: f32, a: f32, b: f32| { let k = ((t - from) / (to - from)).clamp(0.0, 1.0); let k = k * k * (3.0 - 2.0 * k); a + (b - a) * k }; look = if t < 0.9 { go(0.0, 0.35, 0.0, -0.13) } else if t < 1.8 { go(0.9, 1.2, -0.13, 0.13) } else { go(1.8, 2.15, 0.13, 0.0) }; if (1.0..1.16).contains(&t) { lid = ((t - 1.07).abs() / 0.09).max(0.1) } }
        let ink = Color::of((0x17, 0x1D, 0x33)); for side in [-1.0, 1.0] { let h = s * 0.3 * lid; self.fill(Rect::new(r.x + s * (0.5 + side * 0.1425 + look - 0.0675), r.y + s * 0.47 - h / 2.0, s * 0.135, h), (s * 0.07).min(h / 2.0), ink) }
    }
}
/// A Windows font for the text boxes Windows draws itself.
pub fn gdi_font(size: f32, scale: f32) -> HFONT { unsafe { CreateFontW(-(size * scale).round() as i32, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, PCWSTR(family().as_ptr())) } }

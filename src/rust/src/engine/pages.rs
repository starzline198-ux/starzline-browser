//! Serves starzline:// pages from inside the program. Nothing here is reachable from a website.
use super::com::text;
use super::{env, tab::Tab};
use crate::core::{favicons, paths, settings};
use crate::ui::theme;
use std::borrow::Cow;
use std::rc::Rc;
use url::Url;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::HSTRING;

include!(concat!(env!("OUT_DIR"), "/web.rs"));

const PAGES: &[(&str, &str)] = &[("newtab", "New tab"), ("private", "Private window"), ("settings", "Settings"), ("history", "History"), ("bookmarks", "Bookmarks"), ("downloads", "Downloads"), ("memory", "Memory manager"), ("extensions", "Extensions"), ("welcome", "Welcome to Starzline")];
/// Only our own files run. Style attributes are needed for positions and sizes set from script.
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'none'; form-action 'none'; frame-ancestors 'none'; base-uri 'none'";

/// The answer to one request: its content and kind, or None for "not found".
type Answer = Option<(Cow<'static, [u8]>, &'static str)>;
///
/// `arriving` means one of our pages is on its way into this tab. It can ask for its styles a moment before the engine says it's there, while `source` is still the page before it.
fn find(url: &str, source: &str, opening: bool, arriving: bool, private: bool) -> Answer {
    let u = Url::parse(url).ok()?; let path = u.path(); let front = path.is_empty() || path == "/";
    // files are only handed to our own pages, so a site can't ask for icons to learn where you've been
    let packed = FILES.iter().any(|f| f.0 == path); // the same for everyone, so they give nothing away
    if !front && !source.starts_with("starzline://") && !(arriving && packed) { return None }
    let mut page = u.host_str()?; if !PAGES.iter().any(|p| p.0 == page) { return None } if page == "newtab" && private { page = "private" }
    if front { let title = PAGES.iter().find(|p| p.0 == page)?.1; return Some((html(page, title, private, opening && (source.is_empty() || source == "about:blank" || source.starts_with("starzline://"))).into_bytes().into(), "text/html; charset=utf-8")) }
    match path {
        "/favicon" => { let q = u.query_pairs().find(|q| q.0 == "u").map(|q| q.1.into_owned()).or_else(|| u.query_pairs().next().map(|q| q.1.into_owned()))?; Some((favicons::bytes(&q)?.into(), "image/png")) }
        "/background" => Some((std::fs::read(paths::file("background.img")).ok()?.into(), "image/jpeg")),
        _ => { let f = FILES.iter().find(|f| f.0 == path)?; let kind = match path.rsplit('.').next() { Some("js") => "text/javascript; charset=utf-8", Some("css") => "text/css; charset=utf-8", Some("svg") => "image/svg+xml", Some("webp") => "image/webp", Some("ttf") => "font/ttf", _ => "image/png" }; Some((f.1.into(), kind)) }
    }
}
pub fn serve(t: &Rc<Tab>, a: &ICoreWebView2WebResourceRequestedEventArgs) {
    let Some(e) = env::current() else { return }; let url = unsafe { a.Request() }.map(|r| text(|p| unsafe { r.Uri(p) })).unwrap_or_default(); let from = t.core().map(|c| text(|p| unsafe { c.Source(p) })).unwrap_or_default();
    let mut what = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default(); let opening = unsafe { a.ResourceContext(&mut what) }.is_ok() && what == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT;
    let (code, word, body, kind) = match find(&url, &from, opening, t.arriving.get(), t.private) { Some((b, k)) => (200, "OK", b, k), None if opening => (404, "Not found", Cow::Borrowed(&b"<!doctype html><title>No such page</title><body text=\"#8a8a8a\"><p>There's no Starzline page with that name."[..]), "text/html; charset=utf-8"), None => (404, "Not found", Cow::Borrowed(&b"There's no Starzline page with that name."[..]), "text/plain; charset=utf-8") };
    let head = format!("Content-Type: {kind}\r\nContent-Security-Policy: {CSP}\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store"); let s = unsafe { SHCreateMemStream(Some(&body)) };
    match unsafe { e.CreateWebResourceResponse(s.as_ref(), code, &HSTRING::from(word), &HSTRING::from(head)) } { Ok(r) => { let _ = unsafe { a.SetResponse(&r) }; } Err(e) => paths::log(format!("Internal page: {e}")) }
}
/// `words`: whether to write the settings into it. Only when a tab is opening the page, never when a website asks for the file.
fn html(page: &str, title: &str, private: bool, words: bool) -> String {
    let [a, on, text] = theme::accent_hex(private); let script = if page == "private" { "newtab" } else { page }; let sky = script == "welcome" || page == "private" || script == "newtab" && settings::cur().background == "sky"; let ahead: String = ["ui", "icons", "walls", "sky", "skydata"].iter().filter(|n| (!n.starts_with("sky") || sky) && FILES.iter().any(|f| f.0 == format!("/{n}.js"))).map(|n| format!("<link rel=\"modulepreload\" href=\"/{n}.js\">")).collect(); let words = if words { format!("<script type=\"application/json\" id=\"init\">{}</script>", super::bridge::first_words(private).to_string().replace('<', "\\u003c")) } else { String::new() };
    format!("<!DOCTYPE html><html lang=\"en\" data-theme=\"{}\" data-private=\"{}\" data-density=\"{}\" style=\"--accent:{a};--on-accent:{on};--accent-text:{text}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{title}</title><link rel=\"stylesheet\" href=\"/ui.css\"><link rel=\"preload\" as=\"font\" type=\"font/ttf\" crossorigin href=\"/figtree-400.ttf\">{ahead}</head><body data-page=\"{page}\">{words}<script type=\"module\" src=\"/{script}.js\"></script></body></html>", if private { "dark" } else { theme::look() }, private as u8, settings::cur().density)
}

/// One of the files packed into the program.
pub fn file(name: &str) -> Option<&'static [u8]> { FILES.iter().find(|f| f.0 == name).map(|f| f.1) }
/// Whether a wallpaper by this name comes with Starzline.
pub fn has_wall(id: &str) -> bool { let start = format!("/walls/{id}."); !id.is_empty() && FILES.iter().any(|f| f.0.starts_with(&start)) }

/// Whether the new tab page, asked for from there, comes with the settings inside.
#[cfg(test)]
pub fn told(from: &str, opening: bool) -> bool { String::from_utf8_lossy(&find("starzline://newtab/", from, opening, false, false).unwrap().0).contains("id=\"init\"") }
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn only_our_pages_get_our_files() {
        let ask = |url, source, arriving| find(url, source, false, arriving, false).is_some(); assert!(!ask("starzline://settings/ui.css", "https://example.com/", false)); assert!(ask("starzline://settings/ui.css", "starzline://settings/", false)); assert!(find("starzline://nothing/", "", true, false, false).is_none());
        assert!(ask("starzline://newtab/ui.css", "about:blank", true)); assert!(ask("starzline://newtab/ui.js", "https://example.com/", true)); for private in ["starzline://newtab/favicon?u=https://example.com/", "starzline://newtab/background"] { assert!(!ask(private, "https://example.com/", true), "{private}") }
        assert!(FILES.iter().any(|f| f.0 == "/logo.png")); for p in PAGES { let s = if p.0 == "private" { "newtab" } else { p.0 }; assert!(FILES.iter().any(|f| f.0 == format!("/{s}.js")), "{s}") }
    }
}

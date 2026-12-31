//! A short list of well-known extensions whose makers offer a ready-made Chromium copy on their own GitHub page.
//! Nothing comes from the Chrome Web Store. We ask GitHub about one only when someone presses its button, or opens the Extensions page with it already added, and check that the file is the one GitHub lists.
use super::extensions::{self, Found};
use crate::core::{Res, say};
use crate::http;
use serde_json::{Value, json};

struct Book { key: &'static str, name: &'static str, about: &'static str, repo: &'static str, /** How the file's name starts and ends. */ file: (&'static str, &'static str) }
const SHELF: &[Book] = &[
    Book { key: "dark-reader", name: "Dark Reader", about: "Makes every website dark", repo: "darkreader/darkreader", file: ("darkreader-chrome-mv3", ".zip") },
    Book { key: "ublock-lite", name: "uBlock Origin Lite", about: "A well-known ad blocker, in its lighter form", repo: "uBlockOrigin/uBOL-home", file: ("uBOLite_", ".chromium.zip") },
    Book { key: "sponsorblock", name: "SponsorBlock", about: "Skips sponsor parts in YouTube videos", repo: "ajayyy/SponsorBlock", file: ("ChromeExtension", ".zip") },
    Book { key: "youtube-dislikes", name: "Return YouTube Dislike", about: "Shows how many dislikes a video has", repo: "Anarios/return-youtube-dislike", file: ("return-youtube-dislike-chrome-", ".zip") },
    Book { key: "stylus", name: "Stylus", about: "Changes how websites look, with your own styles", repo: "openstyles/stylus", file: ("stylus-chrome-mv3-", ".zip") },
];
const LARGEST: u64 = 100 << 20;
#[derive(Debug, PartialEq)]
struct Copy { tag: String, url: String, size: u64, sha256: Vec<u8> }

/// Where to ask, and where files must come from. A test can only point it at this PC.
fn places() -> (String, String) { match std::env::var("STARZLINE_SHELF").ok().filter(|t| t.starts_with("http://127.0.0.1:")) { Some(t) => (format!("{t}api/"), format!("{t}files/")), None => ("https://api.github.com/repos/".into(), "https://github.com/".into()) } }
fn book(key: &str) -> Res<&'static Book> { SHELF.iter().find(|b| b.key == key).ok_or("That one isn't on the list".into()) }
/// Finds the file in what GitHub says about the releases, newest first.
fn pick(b: &Book, releases: &Value, from: &str) -> Res<Copy> {
    let none = || format!("{} has no copy for this kind of browser right now", b.name); let home = format!("{from}{}/releases/download/", b.repo);
    let r = releases.as_array().into_iter().flatten().find(|r| r["tag_name"].is_string() && r["draft"] != true && r["prerelease"] != true).ok_or_else(none)?;
    // "ChromeExtension.zip" and not "ChromeExtensionBeta.zip": between the two ends there is only a version, or nothing
    let fits = |n: &str| n.strip_prefix(b.file.0).and_then(|n| n.strip_suffix(b.file.1)).is_some_and(|m| m.is_empty() || m.bytes().any(|c| c.is_ascii_digit()));
    let f = r["assets"].as_array().into_iter().flatten().find(|f| f["name"].as_str().is_some_and(fits)).ok_or_else(none)?;
    let (url, size) = (f["browser_download_url"].as_str().unwrap_or(""), f["size"].as_u64().unwrap_or(0)); let sha256 = f["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).and_then(crate::update::unhex).filter(|h| h.len() == 32).ok_or("GitHub gave no fingerprint for the file, so it can't be checked")?;
    if !url.starts_with(&home) || !(1..=LARGEST).contains(&size) { return Err("The download isn't where it should be, so it was left alone".into()) } Ok(Copy { tag: r["tag_name"].as_str().unwrap_or("").into(), url: url.into(), size, sha256 })
}
fn latest(b: &Book) -> Res<Copy> {
    let (api, from) = places(); let v = http::get(&format!("{api}{}/releases?per_page=20", b.repo), 15_000).map_err(|e| if e.ends_with("403") || e.ends_with("429") { "GitHub is asking for a short break. Try again in an hour.".into() } else { e })?; pick(b, &serde_json::from_slice(&v).map_err(|_| "GitHub's answer couldn't be read")?, &from)
}
pub fn list() -> Value { let have = extensions::from_shelf(); SHELF.iter().map(|b| json!({"key": b.key, "name": b.name, "about": b.about, "home": format!("https://github.com/{}", b.repo), "have": have.contains_key(b.key)})).collect() }
/// The newest release, if it isn't the one that's here.
pub fn newer(key: &str) -> Res<Option<String>> { let b = book(key)?; let Some(have) = extensions::from_shelf().remove(key) else { return Ok(None) }; Ok(Some(latest(b)?.tag).filter(|t| *t != have)) }
/// Downloads, checks and unpacks one. Nothing is added until the person has seen what it can do.
pub fn fetch(key: &str) -> Res<Found> {
    let b = book(key)?; let c = latest(b)?; let mut got = vec![]; let code = http::send(&http::Request { method: "GET", url: &c.url, headers: &[], body: &[], timeout: 30_000 }, |p| { got.extend_from_slice(p); got.len() as u64 <= c.size })?;
    if !(200..300).contains(&code) { return Err(format!("The server answered {code}")) } if got.len() as u64 != c.size || crate::update::sha256(&got)?[..] != c.sha256[..] { return Err("The file that arrived isn't the one GitHub lists, so it was thrown away. Try again.".into()) }
    let f = crate::core::paths::file(&format!("Extensions/{}.zip", crate::core::new_id())); std::fs::create_dir_all(f.parent().unwrap_or(&f)).map_err(say)?; std::fs::write(&f, &got).map_err(say)?; let x = extensions::open_file(&f); let _ = std::fs::remove_file(&f); let mut x = x?;
    if x.too_old() { return Err("It's an older kind of extension that Chromium browsers no longer run".into()) } x.shelf = Some((key.into(), c.tag)); Ok(x)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn only_the_right_file_from_the_right_place() {
        let b = book("sponsorblock").unwrap(); let d = format!("sha256:{}", "ab".repeat(32)); let at = "https://github.com/ajayyy/SponsorBlock/releases/download/6.1.7/"; let f = |n: &str, url: &str, d: &str| json!({"name": n, "size": 10, "digest": d, "browser_download_url": url}); let good = f("ChromeExtension.zip", &format!("{at}ChromeExtension.zip"), &d);
        let r = |tag: &str, a: Vec<Value>| json!([{"tag_name": tag, "assets": a}]); let go = |v: &Value| pick(b, v, "https://github.com/"); assert_eq!(go(&r("6.1.7", vec![f("ChromeExtensionBeta.zip", &format!("{at}b"), &d), good.clone()])).unwrap().url, format!("{at}ChromeExtension.zip"));
        assert!(go(&r("6", vec![f("ChromeExtension.zip", "https://github.com/someone/else/releases/download/1/ChromeExtension.zip", &d)])).is_err()); assert!(go(&r("6", vec![f("ChromeExtension.zip", &format!("{at}x"), "")])).is_err()); assert!(go(&json!([])).is_err()); assert!(go(&json!({"message": "no"})).is_err());
    }
}

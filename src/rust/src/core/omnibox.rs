//! Decides whether what someone typed is an address or a search.
use super::settings::search_url;
use std::collections::HashSet;
use std::sync::OnceLock;
use url::{Host, Url};

#[derive(Clone, Default, Debug)]
pub struct Resolved {
    pub url: String,
    pub search: bool,
    /// True when we guessed https, so a site that only speaks http can be retried.
    pub guessed: bool,
}

fn tlds() -> &'static HashSet<&'static str> {
    static T: OnceLock<HashSet<&'static str>> = OnceLock::new();
    T.get_or_init(|| include_str!("../../../Starzline/Assets/tlds.txt").lines().map(str::trim).filter(|l| !l.is_empty()).collect())
}
fn web(url: &str) -> Option<Url> { Url::parse(url).ok().filter(|u| matches!(u.scheme(), "http" | "https")) }
pub fn is_web_url(url: &str) -> bool { web(url).is_some() }

/// The address in its full form. Our own pages always end in a slash, as the engine reports them.
fn full(u: &Url) -> String { let s = u.to_string(); if u.scheme() == "starzline" && u.path().is_empty() { let at = s.find(['?', '#']).unwrap_or(s.len()); return format!("{}/{}", &s[..at], &s[at..]) } s }

pub fn resolve(input: &str, add_dot_com: bool) -> Resolved {
    let t = input.trim();
    if t.is_empty() { return Resolved { url: "starzline://newtab/".into(), ..Default::default() } }
    if add_dot_com && t.chars().all(|c| c.is_alphanumeric() || c == '-') { return Resolved { url: format!("https://www.{}.com/", t.to_lowercase()), guessed: true, ..Default::default() } }

    let to = |url: String| Resolved { url, ..Default::default() };
    if let Some((s, _)) = t.split_once(':') && s.starts_with(|c: char| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c)) {
        match s.to_ascii_lowercase().as_str() {
            "http" | "https" => if let Some(u) = web(t) { return to(u.into()) },
            "view-source" => return to(t.into()),
            "file" | "starzline" | "chrome-extension" => if let Ok(u) = Url::parse(t) { return to(full(&u)) },
            _ if t.eq_ignore_ascii_case("about:blank") => return to("about:blank".into()),
            // anything else with a colon (javascript:, "define: word", "note: x") is a search unless it is host:port, below
            _ => {}
        }
    }
    let b = t.as_bytes();
    if b.len() > 2 && b[0].is_ascii_alphabetic() && &b[1..3] == b":\\" && let Ok(u) = Url::from_file_path(t) { return to(u.into()) }
    if let Some(local) = looks_like_host(t) && let Some(u) = web(&format!("{}{t}", if local { "http://" } else { "https://" })) { return Resolved { url: u.into(), guessed: !local, search: false } }
    Resolved { url: search_url(t), search: true, guessed: false }
}

/// None if it isn't a host. Otherwise whether it is on this PC or the local network.
fn looks_like_host(t: &str) -> Option<bool> {
    let authority = &t[..t.find(['/', '?', '#']).unwrap_or(t.len())];
    if authority.chars().any(char::is_whitespace) || authority.contains('@') { return None }
    if authority.starts_with('[') && authority.contains(']') { return Some(true) }
    let (mut host, mut port) = (authority, false);
    if let Some((h, p)) = authority.rsplit_once(':') && !h.is_empty() { if !p.parse::<u16>().is_ok_and(|p| p > 0) { return None } host = h; port = true }
    let host = host.trim_end_matches('.').to_lowercase();
    if host == "localhost" || host.ends_with(".localhost") { return Some(true) }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() == 4 && labels.iter().all(|l| (1..=3).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_digit())) { return host.parse::<std::net::Ipv4Addr>().ok().map(|_| true) }
    let ok = |l: &str| l.chars().count() <= 63 && !l.is_empty() && !l.starts_with('-') && !l.ends_with('-') && l.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-');
    if !labels.iter().all(|l| ok(l)) { return None }
    let tld = *labels.last()?;
    if labels.len() == 1 { return port.then_some(true) }
    if matches!(tld, "local" | "lan" | "test" | "internal") { return Some(true) }
    (tlds().contains(tld) || !tld.is_ascii()).then_some(false)
}

/// A site's name for a question. A long one loses its start, never its end, because the end says whose site it is.
pub fn short_host(h: &str) -> String { let n = h.chars().count(); if n <= 42 { h.into() } else { format!("…{}", h.chars().skip(n - 41).collect::<String>()) } }
/// The short form shown while the address bar isn't being edited.
pub fn display(url: &str) -> String {
    if url.is_empty() || url.starts_with("starzline://newtab") || url.starts_with("starzline://private") { return String::new() }
    let Ok(u) = Url::parse(url) else { return url.into() };
    match u.scheme() {
        "starzline" => format!("starzline://{}", u.host_str().unwrap_or("")),
        "http" | "https" => {
            let mut s = host_of(url);
            if let Some(p) = u.port() { s += &format!(":{p}") }
            let rest = &u[url::Position::BeforePath..];
            if rest != "/" { s += rest }
            s
        }
        _ => url.into(),
    }
}

pub fn host_of(url: &str) -> String {
    let Ok(u) = Url::parse(url) else { return String::new() };
    let h = u.host_str().unwrap_or("");
    h.strip_prefix("www.").filter(|r| !r.is_empty()).unwrap_or(h).to_string()
}
pub fn is_domain(url: &str) -> bool { matches!(web(url).as_ref().and_then(Url::host), Some(Host::Domain(_))) }
pub fn origin(url: &str) -> Option<String> { web(url).map(|u| format!("{}/", u.origin().ascii_serialization())) }

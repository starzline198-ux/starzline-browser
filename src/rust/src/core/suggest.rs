use super::{bookmarks, has, history, omnibox::{self, display}, settings};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Go, Search, History, Bookmark, Tab }
#[derive(Clone)]
pub struct Suggestion { pub kind: Kind, pub text: String, pub detail: String, pub url: String, pub tab: u32 }

/// Instant results from this PC. `tabs` are the open ones: number, title, address.
pub fn local(text: &str, tabs: &[(u32, String, String)]) -> Vec<Suggestion> {
    let r = omnibox::resolve(text, false); let q = text.trim(); let mut seen = HashSet::from([r.url.clone()]);
    let mut out = vec![Suggestion { kind: if r.search { Kind::Search } else { Kind::Go }, text: q.into(), detail: if r.search { format!("Search {}", settings::engine_name()) } else { "Go to address".into() }, url: r.url, tab: 0 }];
    for (id, title, url) in tabs.iter().filter(|t| has(&t.1, q) || has(&t.2, q)).take(2) { if seen.insert(url.clone()) { out.push(Suggestion { kind: Kind::Tab, text: title.clone(), detail: "Switch to this tab".into(), url: url.clone(), tab: *id }) } }
    for b in bookmarks::search(text, 3) { let u = b.address().to_string(); if seen.insert(u.clone()) { out.push(Suggestion { kind: Kind::Bookmark, text: b.title, detail: display(&u), url: u, tab: 0 }) } }
    for h in history::suggest(text, 5) { if seen.insert(h.url.clone()) { let d = display(&h.url); out.push(Suggestion { kind: Kind::History, text: if h.title.is_empty() { d.clone() } else { h.title }, detail: d, url: h.url, tab: 0 }) } }
    out
}

/// Only plain words are sent, never something that looks like an address or could be a secret link.
pub fn may_send(text: &str) -> bool { settings::cur().suggestions && source().is_some() && text.chars().count() < 120 && !text.contains("://") && !text.contains('@') && omnibox::resolve(text, false).search }

/// Where suggestions come from: the search engine that was chosen, never another one. Bing and a search address someone put in themselves have none.
pub fn source() -> Option<&'static str> {
    Some(match settings::cur().search_engine.as_str() { "google" => "https://suggestqueries.google.com/complete/search?client=firefox&ie=utf-8&oe=utf-8&q=", "duckduckgo" => "https://duckduckgo.com/ac/?type=list&q=", "brave" => "https://search.brave.com/api/suggest?q=", "ecosia" => "https://ac.ecosia.org/autocomplete?type=list&q=", _ => return None })
}
/// The search engine's suggestions. Sends it what's typed, so this is off in private windows and can be turned off.
pub async fn online(text: String) -> Vec<String> {
    let Some(at) = source() else { return vec![] }; let url = format!("{at}{}", settings::encode(&text));
    let Some(Ok(r)) = crate::exec::background(move || crate::http::get(&url, 3000)).await else { return vec![] };
    let j: serde_json::Value = serde_json::from_slice(&r).unwrap_or_default();
    j[1].as_array().into_iter().flatten().filter_map(|x| x.as_str()).filter(|s| !s.trim().is_empty()).take(6).map(String::from).collect()
}

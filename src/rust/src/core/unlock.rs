//! Sites where copying and the right-click menu always work, whatever the site would like. Chosen one site at a time. Private windows remember theirs only until Starzline closes.
use super::{omnibox, settings};
use crate::events::{Event, fire};
use std::cell::RefCell;

thread_local! { static PRIVATE: RefCell<Vec<String>> = const { RefCell::new(vec![]) }; }

fn covers(site: &str, host: &str) -> bool { !site.is_empty() && (host == site || host.strip_suffix(site).is_some_and(|h| h.ends_with('.'))) }
pub fn sites(private: bool) -> Vec<String> { let mut l = settings::cur().copy_sites.clone(); if private { PRIVATE.with(|p| l.extend(p.borrow().iter().cloned())) } l }
pub fn on(url: &str, private: bool) -> bool { let h = omnibox::host_of(url); sites(private).iter().any(|s| covers(s, &h)) }
pub fn set(url: &str, private: bool, on: bool) {
    let h = omnibox::host_of(url); let site = h.strip_prefix("www.").unwrap_or(&h).to_string(); if site.is_empty() { return }
    if private { PRIVATE.with(|p| { let mut l = p.borrow_mut(); l.retain(|s| !covers(s, &h)); if on { l.push(site) } }); return fire(Event::Setting("copySites".into())) }
    { let mut s = settings::edit(); s.copy_sites.retain(|s| !covers(s, &h)); if on { s.copy_sites.push(site) } } settings::touch("copySites")
}

/// Runs apart from the page's own scripts and before them, so the page can't see it or get in first. It lets the page do everything except refuse a right-click, a selection or a copy.
const FREE: &str = r#"(()=>{if(globalThis.__szFree)return;let on=false,sheet;
const stop=e=>{if(on&&e.isTrusted)e.stopImmediatePropagation()};
const look=()=>{if(!on)return;try{sheet||(sheet=new CSSStyleSheet,sheet.replaceSync('*{-webkit-user-select:text!important;user-select:text!important}'));if(!document.adoptedStyleSheets.includes(sheet))document.adoptedStyleSheets=[...document.adoptedStyleSheets,sheet]}catch{}};
const words=e=>{const t=e.target;if(!(t instanceof Element)||t.closest('a,button,summary,select,input,textarea,label,canvas,video,audio,[contenteditable],[draggable=true],[role=button],[role=slider],[role=tab],[role=menuitem],[role=option]')||/pointer|grab|move|resize/.test(getComputedStyle(t).cursor))return false;const p=document.caretPositionFromPoint?.(e.clientX,e.clientY),n=p&&p.offsetNode;if(!n||n.nodeType!==3||!n.data.trim())return false;const r=document.createRange();r.selectNodeContents(n);return[...r.getClientRects()].some(b=>e.clientX>=b.left&&e.clientX<=b.right&&e.clientY>=b.top&&e.clientY<=b.bottom)};
for(const k of['contextmenu','selectstart','copy','cut'])addEventListener(k,stop,true);
for(const k of['mousedown','pointerdown','mouseup','pointerup'])addEventListener(k,e=>{if(!on)return;look();if(e.button===2||e.button===0&&k==='mousedown'&&words(e))stop(e)},true);
addEventListener('keydown',e=>{if(e.ctrlKey&&!e.altKey&&!e.shiftKey&&/^[acx]$/i.test(e.key))stop(e)},true);
addEventListener('DOMContentLoaded',look);addEventListener('load',look);
globalThis.__szFree=v=>{on=v;if(v)look();else if(sheet)document.adoptedStyleSheets=document.adoptedStyleSheets.filter(s=>s!==sheet)}})();"#;
/// For every page from its first moment: switches itself on where it was asked for. Parts of a page follow the page they're in.
pub fn script(sites: &[String]) -> String {
    let list = serde_json::to_string(sites).unwrap_or_else(|_| "[]".into());
    format!("(()=>{{if(!/^https?:$/.test(location.protocol)&&!location.ancestorOrigins.length)return;let h=location.hostname;const a=location.ancestorOrigins;if(a.length)try{{h=new URL(a[a.length-1]).hostname}}catch{{}}if(!{list}.some(s=>h===s||h.endsWith('.'+s)))return;{FREE}__szFree(true)}})()")
}
/// For the page that's open now.
pub fn now(on: bool) -> String { if on { format!("{FREE}__szFree(true);true") } else { "typeof __szFree==='function'&&__szFree(false);true".into() } }

#[cfg(test)]
mod tests { #[test] fn covers_the_site_and_what_is_under_it() { use super::covers; assert!(covers("example.com", "example.com")); assert!(covers("example.com", "www.example.com")); assert!(!covers("example.com", "badexample.com")); assert!(!covers("a.example.com", "example.com")); assert!(!covers("", "example.com")); } }

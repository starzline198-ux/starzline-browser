//! Sign-ins brought over from a file that Google's or another password manager made. Windows encrypts them for this person's account.
//! They're only handed out to fill in a page (`secret`), when someone picks one. Nothing here gives a password to a page of ours, to Orb or to the log.
use super::{Res, paths, say, shell::seal};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use url::Url;

const SALT: &[u8] = b"Starzline.Passwords";
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Login { /** Where it belongs, like https://example.com, with nothing after it. */ pub site: String, pub user: String, secret: String, #[serde(default)] at: i64 }

thread_local! { static ALL: RefCell<Option<Res<Vec<Login>>>> = const { RefCell::new(None) }; }
fn file() -> std::path::PathBuf { paths::file("passwords.dat") }
/// Everything there is, or why it can't be read. A file that can't be opened is never treated as empty, so it can't be overwritten by accident.
fn load() -> Res<Vec<Login>> {
    ALL.with(|a| a.borrow_mut().get_or_insert_with(|| {
        let b = match std::fs::read(file()) { Ok(b) => b, Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]), Err(e) => return Err(say(e)) };
        seal(&b, SALT, false).and_then(|b| serde_json::from_slice(&b).map_err(say)).map_err(|_| "The saved passwords belong to another Windows account or are damaged, so they can't be opened.".to_string())
    }).clone())
}
fn keep(l: Vec<Login>) -> Res<()> {
    if l.is_empty() { return clear() } let b = seal(&serde_json::to_vec(&l).map_err(say)?, SALT, true)?; let (f, new) = (file(), file().with_extension("new")); std::fs::write(&new, b).map_err(say)?; std::fs::rename(new, f).map_err(say)?; ALL.set(Some(Ok(l))); Ok(())
}
/// Forgets the ones added since then (Unix milliseconds), or all of them for 0.
pub fn forget(from: i64) -> Res<()> { if from <= 0 { return clear() } let mut l = load()?; let n = l.len(); l.retain(|x| x.at < from); if l.len() < n { keep(l)? } Ok(()) }
pub fn clear() -> Res<()> { match std::fs::remove_file(file()) { Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(say(e)), _ => {} } ALL.set(Some(Ok(vec![]))); Ok(()) }

/// The secure site an address belongs to. Nothing else can have a password filled in.
pub fn site(url: &str) -> Option<String> { let u = Url::parse(url).ok()?; (u.scheme() == "https" && u.host_str().is_some()).then(|| u.origin().ascii_serialization()) }
/// example.com and www.example.com are run by the same people. No other two addresses are taken to be.
fn same(a: &str, b: &str) -> bool { let bare = |s: &str| s.strip_prefix("https://www.").or_else(|| s.strip_prefix("https://")).unwrap_or(s).to_string(); bare(a) == bare(b) }
/// The names saved for a page, without their passwords.
pub fn users(url: &str) -> Vec<String> { let Some(s) = site(url) else { return vec![] }; load().unwrap_or_default().into_iter().filter(|l| same(&l.site, &s)).map(|l| l.user).collect() }
/// For filling in a page after someone has picked this name for it.
pub fn secret(url: &str, user: &str) -> Option<String> { let s = site(url)?; load().ok()?.into_iter().find(|l| l.user == user && same(&l.site, &s)).map(|l| l.secret) }
/// Sites and names, for the list in Settings.
pub fn list() -> Res<Vec<(String, String)>> { let mut l: Vec<_> = load()?.into_iter().map(|l| (l.site, l.user)).collect(); l.sort_by_key(|x| x.0.trim_start_matches("https://").trim_start_matches("www.").to_string()); Ok(l) }
pub fn remove(site: &str, user: &str) -> Res<()> { let mut l = load()?; l.retain(|x| x.site != site || x.user != user); keep(l) }

/// Splits a CSV file into rows. Values in quotes can hold commas, line breaks and doubled quotes.
fn rows(t: &str) -> Vec<Vec<String>> {
    let (mut all, mut row, mut v, mut quoted) = (vec![], vec![], String::new(), false); let mut c = t.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(x) = c.next() { match x {
        '"' if quoted && c.peek() == Some(&'"') => { c.next(); v.push('"') } '"' => quoted = !quoted, ',' if !quoted => row.push(std::mem::take(&mut v)),
        '\r' if !quoted => {} '\n' if !quoted => { row.push(std::mem::take(&mut v)); all.push(std::mem::take(&mut row)) } x => v.push(x),
    } }
    if !v.is_empty() || !row.is_empty() { row.push(v); all.push(row) } all
}
/// Reads the file Chrome, Google, Edge, Brave or Firefox writes. The second number is how many lines were for apps or insecure sites.
pub fn read(text: &str) -> Res<(Vec<Login>, usize)> {
    let mut r = rows(text).into_iter(); let head = r.next().unwrap_or_default(); let at = |n: &str| head.iter().position(|h| h.trim().eq_ignore_ascii_case(n)); let (Some(u), Some(n), Some(p)) = (at("url"), at("username"), at("password")) else { return Err("That isn't a password file from a browser".into()) };
    let (mut l, mut left) = (vec![], 0); for x in r { let g = |i: usize| x.get(i).map(String::as_str).unwrap_or(""); if x.len() < 2 { continue } match site(g(u)) { Some(site) if !g(p).is_empty() => l.push(Login { site, user: g(n).into(), secret: g(p).into(), at: super::now() }), _ => left += 1 } } Ok((l, left))
}
/// Adds what was read. The file's password wins over an older one for the same name. Answers how many are new or changed.
pub fn add(l: Vec<Login>) -> Res<usize> {
    let mut all = load()?; let mut n = 0; for x in l { match all.iter_mut().find(|a| a.site == x.site && a.user == x.user) { Some(a) if a.secret == x.secret => {} Some(a) => { *a = x; n += 1 } None => { all.push(x); n += 1 } } } if n > 0 { keep(all)? } Ok(n)
}

/// Finds where a page asks for a name and password. Forms for making an account or changing a password don't count.
const FIND: &str = r#"const seen=e=>{const r=e.getBoundingClientRect(),s=getComputedStyle(e);return r.width>12&&r.height>8&&s.visibility!=='hidden'&&+s.opacity>.05&&!e.disabled&&!e.readOnly},all=[];
(function walk(n){for(const e of n.querySelectorAll('*')){if(e.shadowRoot)walk(e.shadowRoot);if(e.localName==='input'&&/^(text|email|tel|password)$/.test(e.type)&&seen(e))all.push(e)}})(document);
const auto=e=>(e.getAttribute('autocomplete')||'').toLowerCase(),pws=all.filter(e=>e.type==='password'),pw=pws.find(e=>auto(e).includes('current-password'))||(pws.length===1&&!auto(pws[0]).includes('new-password')?pws[0]:null),names=all.filter(e=>e.type!=='password'&&!auto(e).includes('one-time-code')),
named=e=>auto(e).includes('username')||/user|login|identifier|e-?mail/i.test(e.name+' '+e.id);
let who=null;if(pw){const before=names.filter(e=>(e.form===pw.form)&&(e.compareDocumentPosition(pw)&4));who=before.find(named)||before.at(-1)||null}else if(!pws.length)who=names.find(e=>auto(e).includes('username')||/^(user(name)?|login|identifier)/i.test(e.name||e.id))||null;"#;
/// Whether there's somewhere to sign in on the page.
pub fn look() -> String { format!("(()=>{{{FIND}return !!(pw||who)}})()") }
/// Types a name and password in, if the page is still on the site it was picked for.
pub fn fill(site: &str, user: &str, secret: &str) -> String {
    let q = |s: &str| serde_json::Value::from(s).to_string(); format!("(()=>{{if(location.origin!=={})return false;{FIND}const put=(e,v)=>{{Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,v);for(const t of ['input','change'])e.dispatchEvent(new Event(t,{{bubbles:true,composed:true}}))}};if(who&&{u})put(who,{u});if(pw){{(globalThis.__szKept??=new WeakSet()).add(pw);put(pw,{})}}(pw||who)?.focus();return !!(pw||who)}})()", q(site), q(secret), u = q(user))
}

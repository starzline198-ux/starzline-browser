//! Talks to any service that speaks the OpenAI chat format. Keys are encrypted for this Windows account.
use crate::core::{Res, paths, settings};
use crate::events::Event;
use crate::exec::{self, background};
use crate::http::{self, Request};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use url::Url;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::*;
use windows::core::PCWSTR;

#[derive(Clone, Copy)]
pub struct Provider { pub id: &'static str, pub name: &'static str, pub url: &'static str, pub model: &'static str, pub needs_key: bool }
/// OpenRouter's free models, best first. It moves down the list when one is busy. The last picks any free model, which can be a weak one.
const BEST: [&str; 2] = ["z-ai/glm-5.3:free", "nvidia/nemotron-3-ultra-550b-a55b:free"]; // never "openrouter/free", which picks any model, weak ones included
pub const PROVIDERS: &[Provider] = &[
    Provider { id: "openrouter", name: "OpenRouter", url: "https://openrouter.ai/api/v1", model: BEST[0], needs_key: true }, Provider { id: "freellmapi", name: "FreeLLMAPI on this PC", url: "http://localhost:3001/v1", model: "auto", needs_key: true },
    Provider { id: "nvidia", name: "NVIDIA", url: "https://integrate.api.nvidia.com/v1", model: "moonshotai/kimi-k3.1-pro", needs_key: true },
    Provider { id: "gemini", name: "Google Gemini", url: "https://generativelanguage.googleapis.com/v1beta/openai", model: "gemini-helium", needs_key: true },
    Provider { id: "ollama", name: "Ollama on this PC", url: "http://localhost:11434/v1", model: "qwen3:4b", needs_key: false }, Provider { id: "custom", name: "Custom", url: "", model: "", needs_key: false },
];
/// Set to stop work that is under way. Seen from every thread.
#[derive(Clone, Default)]
pub struct Stop(Arc<AtomicBool>);
impl Stop { pub fn stop(&self) { self.0.store(true, Ordering::Release) } pub fn stopped(&self) -> bool { self.0.load(Ordering::Acquire) } }
pub const STOPPED: &str = "\u{0}stopped";

pub fn provider() -> Provider { let s = settings::cur(); *PROVIDERS.iter().find(|p| p.id == s.ai_provider).unwrap_or(&PROVIDERS[0]) }
pub fn base_url() -> String { let p = provider(); let s = settings::cur(); (if s.ai_base_url.trim().is_empty() || p.id == "openrouter" { p.url } else { s.ai_base_url.trim() }).trim_end_matches('/').into() }
/// Small models that run on this PC are given less to read at a time.
pub fn roomy() -> bool { provider().id != "ollama" }
pub fn model() -> String { let s = settings::cur(); let m = s.ai_model.trim(); if m.is_empty() { provider().model.into() } else { m.into() } }
fn key_file() -> PathBuf { paths::file(&format!("orb-{}.key", provider().id)) }
pub fn has_key() -> bool { key_file().exists() }
pub fn ready() -> bool { !base_url().is_empty() && (!provider().needs_key || has_key()) }

fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB { CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 } }
/// Windows' own encryption, tied to this person's account.
fn seal(data: &[u8], close: bool) -> Res<Vec<u8>> { unsafe {
    let salt = b"Starzline.Orb"; let mut out = CRYPT_INTEGER_BLOB::default(); let (d, s) = (blob(data), blob(salt));
    if close { CryptProtectData(&d, PCWSTR::null(), Some(&s), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) } else { CryptUnprotectData(&d, None, Some(&s), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out) }.map_err(|e| e.message())?;
    let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec(); let _ = LocalFree(Some(HLOCAL(out.pbData.cast()))); Ok(v)
} }
pub fn set_key(key: &str) -> Res<()> { let f = key_file(); if key.trim().is_empty() { let _ = std::fs::remove_file(f); return Ok(()) } std::fs::write(f, seal(key.trim().as_bytes(), true)?).map_err(|e| e.to_string()) }
fn key() -> Option<String> { String::from_utf8(seal(&std::fs::read(key_file()).ok()?, false).ok()?).ok() }

/// A key or page text must not cross the network unencrypted.
pub fn safe_address(u: &str) -> bool { Url::parse(u).is_ok_and(|u| u.scheme() == "https" || u.scheme() == "http" && is_here(&u)) }
fn is_here(u: &Url) -> bool { match u.host() { Some(url::Host::Domain(d)) => d == "localhost", Some(url::Host::Ipv4(a)) => a.is_loopback(), Some(url::Host::Ipv6(a)) => a.is_loopback(), None => false } }

/// Everything a request needs, gathered on the interface thread so it can be sent from another.
struct Call { url: String, headers: Vec<(String, String)>, body: Vec<u8> }
fn call(path: &str, body: Option<Value>) -> Res<Call> {
    let base = base_url(); if !safe_address(&base) { return Err("The provider address must start with https://, unless it runs on this PC.".into()) } let mut headers = vec![("Content-Type".into(), "application/json".into())]; if let Some(k) = key() { headers.push(("Authorization".into(), format!("Bearer {k}"))) } if provider().id == "openrouter" { headers.push(("X-Title".into(), "Starzline Browser".into())) }
    Ok(Call { url: base + path, headers, body: body.map(|b| b.to_string().into_bytes()).unwrap_or_default() })
}
fn run(c: &Call, piece: impl FnMut(&[u8]) -> bool) -> Res<u32> { let h: Vec<_> = c.headers.iter().map(|h| (h.0.as_str(), h.1.as_str())).collect(); http::send(&Request { method: if c.body.is_empty() { "GET" } else { "POST" }, url: &c.url, headers: &h, body: &c.body, timeout: 300_000 }, piece) }

fn explain(code: u32, body: &str) -> String {
    let p = provider(); let detail = serde_json::from_str::<Value>(body).ok().and_then(|v| v["error"]["message"].as_str().map(String::from));
    match code {
        401 | 403 => format!("{} didn't accept the key. Connect again in Settings.", p.name), 429 if p.id == "openrouter" => "You've hit OpenRouter's free limit (20 requests a minute, 50 a day). Wait a little, or choose another provider in Settings.".into(), 429 => "The provider says that's too many requests. Wait a little and try again.".into(),
        404 => format!("The provider doesn't have the model “{}”. Choose another in Settings.", model()), _ => match detail { Some(d) => format!("The provider returned an error: {}", if d.chars().count() > 200 { d.chars().take(200).collect::<String>() + "…" } else { d }), None => format!("The provider returned an error ({code}).") },
    }
}
fn unreachable() -> String { let p = provider(); let b = base_url(); if Url::parse(&b).is_ok_and(|u| is_here(&u)) { format!("{} isn't answering at {b}. Is it running?", p.name) } else { format!("Couldn't reach {}. Check your connection.", p.name) } }

/// Joins the pieces of a streamed answer: the words so far, and any tools it wants used.
#[derive(Default)]
struct Answer { text: String, calls: BTreeMap<u64, Value>, failed: Option<(u32, String)> }
impl Answer {
    fn take(&mut self, line: &str) -> bool {
        let Some(d) = line.trim().strip_prefix("data:").map(str::trim) else { return false }; let Ok(j) = serde_json::from_str::<Value>(d) else { return false }; if j["error"].is_object() { self.failed = Some((j["error"]["code"].as_u64().unwrap_or(500) as u32, d.into())); return false } let delta = &j["choices"][0]["delta"]; let mut grew = false;
        if let Some(s) = delta["content"].as_str().filter(|s| !s.is_empty()) { self.text += s; grew = true }
        for c in delta["tool_calls"].as_array().into_iter().flatten() {
            let i = c["index"].as_u64().unwrap_or(self.calls.len() as u64); let call = self.calls.entry(i).or_insert_with(|| json!({"id": "", "type": "function", "function": {"name": "", "arguments": ""}})); if let Some(id) = c["id"].as_str().filter(|s| !s.is_empty()) { call["id"] = id.into() } if !c["extra_content"].is_null() { call["extra_content"] = c["extra_content"].clone() } // Gemini wants this back untouched
            for k in ["name", "arguments"] { if let Some(more) = c["function"][k].as_str() { let s = format!("{}{more}", call["function"][k].as_str().unwrap_or("")); call["function"][k] = s.into() } }
        } grew
    }
    fn message(self) -> Value { let mut m = json!({"role": "assistant", "content": self.text}); if !self.calls.is_empty() { let l: Vec<Value> = self.calls.into_values().enumerate().map(|(n, mut c)| { if c["id"] == "" { c["id"] = format!("call_{n}").into() } c }).collect(); m["tool_calls"] = l.into() } m }
}

/// Sends the conversation and streams words back. Returns the finished message, with any tools it wants used.
pub async fn chat(messages: Value, tools: Value, on_text: Rc<dyn Fn(&str)>, stop: &Stop) -> Res<Value> {
    let mut body = json!({"model": model(), "messages": messages, "tools": tools, "stream": true}); if provider().id == "openrouter" { if model() == BEST[0] { body["models"] = json!(BEST) } body["provider"] = json!({"sort": "throughput"}); body["reasoning"] = json!({"effort": "medium"}) } // ask for the fastest host; "low" was quicker but lost track of what was asked
    let c = call("/chat/completions", Some(body))?; thread_local! { static SHOW: RefCell<Option<Rc<dyn Fn(&str)>>> = const { RefCell::new(None) }; } SHOW.with(|s| *s.borrow_mut() = Some(on_text)); let s = stop.clone();
    let work = background(move || {
        let mut a = Answer::default(); let mut rest = vec![]; let mut raw = vec![]; let mut last = Instant::now() - Duration::from_secs(1);
        let code = run(&c, |b| { if raw.len() < 65536 { raw.extend_from_slice(b) } rest.extend_from_slice(b); while let Some(n) = rest.iter().position(|c| *c == b'\n') { let l: Vec<u8> = rest.drain(..=n).collect(); if a.take(&String::from_utf8_lossy(&l)) && last.elapsed().as_millis() > 40 { last = Instant::now(); let t = a.text.clone(); let s = s.clone(); exec::send(move || if !s.stopped() { let f = SHOW.with(|x| x.borrow().clone()); if let Some(f) = f { f(&t) } }) } } !s.stopped() }); a.take(&String::from_utf8_lossy(&rest)); (code, a, String::from_utf8_lossy(&raw).into_owned())
    });
    // stopping shouldn't have to wait for the network
    let (g, l) = exec::later(); let g = Rc::new(RefCell::new(Some(g))); let (g1, g2, s2) = (g.clone(), g, stop.clone()); exec::spawn(async move { let r = work.await; if let Some(g) = g1.borrow_mut().take() { g.give(r) } }); exec::spawn(async move { while g2.borrow().is_some() { if s2.stopped() { g2.borrow_mut().take(); return } exec::sleep(60).await } });
    let r = l.await.flatten(); if stop.stopped() { return Err(STOPPED.into()) } let Some((code, a, raw)) = r else { return Err(unreachable()) };
    match code { Err(_) => Err(unreachable()), Ok(c) if !(200..300).contains(&c) => Err(explain(c, &raw)), Ok(_) => { if let Some((c, d)) = &a.failed { return Err(explain(*c, d)) } if !a.text.is_empty() { let f = SHOW.with(|x| x.borrow().clone()); if let Some(f) = f { f(&a.text) } } Ok(a.message()) } }
}

pub async fn models() -> Res<Vec<String>> {
    let c = call("/models", None)?; let r = background(move || { let mut b = vec![]; run(&c, |p| { b.extend_from_slice(p); b.len() < 32 << 20 }).map(|code| (code, b)) }).await; let Some(Ok((code, b))) = r else { return Err(unreachable()) }; if !(200..300).contains(&code) { return Err(explain(code, "")) } let v: Value = serde_json::from_slice(&b).map_err(|_| "The provider's answer didn't make sense.")?; let open = provider().id == "openrouter";
    // only models that are free right now and can use tools
    let mut l: Vec<String> = v["data"].as_array().into_iter().flatten().filter(|m| !open || m["pricing"]["prompt"] == "0" && m["pricing"]["completion"] == "0" && m["supported_parameters"].as_array().is_some_and(|p| p.iter().any(|x| x == "tools"))).filter_map(|m| m["id"].as_str().map(String::from)).collect(); if open { l.sort_by_key(|x| (BEST.iter().position(|b| b == x).unwrap_or(BEST.len()), x.clone())) } Ok(l)
}
/// A local model stays in memory for minutes after use. Ask Ollama to drop it as soon as the panel closes.
pub fn release_local_model() { if provider().id != "ollama" { return } let Ok(u) = Url::parse(&base_url()) else { return }; let (url, body) = (format!("{}/api/generate", u.origin().ascii_serialization()), json!({"model": model(), "keep_alive": 0}).to_string()); std::thread::spawn(move || { let _ = http::send(&Request { method: "POST", url: &url, headers: &[("Content-Type", "application/json")], body: body.as_bytes(), timeout: 5000 }, |_| true); }); }

fn b64(b: &[u8]) -> String { const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"; let mut s = String::new(); for c in b.chunks(3) { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; for i in 0..=c.len() { s.push(A[(n >> (18 - 6 * i) & 63) as usize] as char) } } s }
fn random(n: usize) -> Res<String> { let mut b = vec![0u8; n]; unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().map_err(|e| e.message())?; Ok(b64(&b)) }
fn sha256(d: &[u8]) -> Res<Vec<u8>> { let mut o = vec![0u8; 32]; unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, d, &mut o) }.ok().map_err(|e| e.message())?; Ok(o) }

/// OpenRouter's sign-in: the person approves in a tab, and a key comes back to this PC. No copying keys around.
pub async fn connect(open: impl Fn(&str)) -> Res<()> {
    thread_local! { static LAST: RefCell<Stop> = RefCell::new(Stop::default()); static BUSY: Cell<u32> = const { Cell::new(0) }; } let stop = Stop::default(); LAST.with(|l| { l.borrow().stop(); *l.borrow_mut() = stop.clone() }); BUSY.set(BUSY.get() + 1);
    let (verifier, state) = (random(48)?, random(16)?); let challenge = b64(&sha256(verifier.as_bytes())?); let l = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?; let port = l.local_addr().map_err(|e| e.to_string())?.port(); l.set_nonblocking(true).map_err(|e| e.to_string())?;
    open(&format!("https://openrouter.ai/auth?callback_url={}&code_challenge={challenge}&code_challenge_method=S256&state={state}&key_label=Starzline", settings::encode(&format!("http://localhost:{port}/callback"))));
    let r = background(move || {
        let end = Instant::now() + Duration::from_secs(600);
        let code = loop {
            if stop.stopped() || Instant::now() > end { return Err(STOPPED.to_string()) } let Ok((mut c, _)) = l.accept() else { std::thread::sleep(Duration::from_millis(120)); continue }; let _ = c.set_nonblocking(false); let _ = c.set_read_timeout(Some(Duration::from_secs(5))); let mut line = String::new(); let _ = BufReader::new(std::io::Read::take(&c, 8192)).read_line(&mut line);
            let q: Vec<(String, String)> = line.split(' ').nth(1).and_then(|p| Url::parse(&format!("http://localhost{p}")).ok()).map(|u| u.query_pairs().into_owned().collect()).unwrap_or_default(); let get = |k: &str| q.iter().find(|x| x.0 == k).map(|x| x.1.clone()); let code = if get("state").as_deref() == Some(&state) { get("code") } else { None };
            let (a, b) = if code.is_some() { ("Connected", "You can close this tab and go back to Orb.") } else { ("That link didn't work", "Start again from the Orb panel.") }; let html = format!("<!doctype html><meta charset=utf-8><title>Orb</title><body style='font:16px Segoe UI;background:#20283F;color:#EDF0FA;padding:15vh 12vw'><h2>{a}</h2><p>{b}</p>"); let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}", html.len()); if let Some(c) = code { break c }
        };
        let body = json!({"code": code, "code_verifier": verifier, "code_challenge_method": "S256"}).to_string(); let mut out = vec![]; let r = http::send(&Request { method: "POST", url: "https://openrouter.ai/api/v1/auth/keys", headers: &[("Content-Type", "application/json")], body: body.as_bytes(), timeout: 30_000 }, |b| { out.extend_from_slice(b); out.len() < 1 << 20 });
        let key = r.ok().filter(|c| (200..300).contains(c)).and_then(|_| serde_json::from_slice::<Value>(&out).ok()).and_then(|v| v["key"].as_str().map(String::from)); key.ok_or_else(|| "OpenRouter didn't finish connecting. Try again.".to_string())
    }).await.unwrap_or_else(|| Err(STOPPED.into()))?;
    settings::set("aiProvider", "openrouter".into())?; set_key(&r)?; crate::events::fire(Event::Setting("aiProvider".into())); Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn joins_a_streamed_answer() {
        let mut a = Answer::default(); for l in ["data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}", ": note", "data: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}", "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"name\":\"cl\",\"arguments\":\"{\\\"n\"}}]}}]}", "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"name\":\"ick\",\"arguments\":\"\\\":1}\"}}]}}]}", "data: [DONE]"] { a.take(l); }
        let m = a.message(); assert_eq!(m["content"], "Hello"); assert_eq!(m["tool_calls"][0]["function"]["name"], "click"); assert_eq!(m["tool_calls"][0]["function"]["arguments"], "{\"n\":1}"); assert_eq!(m["tool_calls"][0]["id"], "call_0");
    }
    #[test] fn keys_never_cross_the_network_in_the_open() { for (u, ok) in [("https://a.b/v1", true), ("http://localhost:3001/v1", true), ("http://127.0.0.1/v1", true), ("http://a.b/v1", false), ("http://localhost.evil.com", false), ("ftp://localhost", false)] { assert_eq!(safe_address(u), ok, "{u}") } }
    #[test] fn encryption_round_trips() { let s = seal(b"secret", true).unwrap(); assert!(!s.windows(6).any(|w| w == b"secret")); assert_eq!(seal(&s, false).unwrap(), b"secret"); assert_eq!(b64(&sha256(b"abc").unwrap()), "ungWv48Bz-pBQUDeXa4iI7ADYaOWF3qctBD_YfIAFa0") }
}

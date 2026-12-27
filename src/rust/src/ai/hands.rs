//! Orb's eyes and hands on a page: its visible cursor, real mouse and keyboard input, reading, and pulling out data.
//! Everything runs in an isolated world, so the page can't see, change or imitate it.
use crate::core::{Res, omnibox};
use crate::engine::tab::Tab;
use crate::exec::sleep;
use serde_json::{Map, Value, json};
use std::rc::Rc;
use std::time::{Duration, Instant};

const SCRIPT: &str = include_str!("hands.js");
/// Ready once the page has been parsed and its content has stopped changing for a moment; slow images and ads aren't waited for.
const CALM: &str = "new Promise(r=>{if(document.readyState==='loading'||!document.body)return r(false);let q;const m=new MutationObserver(()=>{clearTimeout(q);q=setTimeout(done,140)}),done=()=>{m.disconnect();clearTimeout(c);r(true)},c=setTimeout(done,1100);m.observe(document.body,{childList:true,subtree:true});q=setTimeout(done,140)})";

/// Carries on as soon as the page is calm, instead of waiting a fixed time.
pub async fn settle(t: &Rc<Tab>, grace: u32) {
    sleep(grace).await; let end = Instant::now() + Duration::from_secs(12); while !t.awake() && Instant::now() < end { sleep(40).await }
    while Instant::now() < end { if t.eval(CALM.into(), 2500).await == Ok(Value::Bool(true)) { return } sleep(60).await }
}
async fn ensure(t: &Rc<Tab>) -> Res<()> { t.eval(format!("globalThis.__sz||({SCRIPT});__sz.tint({})", json!(crate::ui::theme::accent_hex(t.private)[0])), 5000).await.map(|_| ()) }
pub async fn read(t: &Rc<Tab>, most: usize) -> Res<Value> { ensure(t).await?; t.eval(format!("__sz.read({most})"), 8000).await }
/// Where these words are on the page that's open.
pub async fn find_here(t: &Rc<Tab>, words: &str) -> Res<Value> { ensure(t).await?; t.eval(format!("__sz.here({})", json!(words)), 6000).await }
/// Where these words are on the other pages of the same site, and in its scripts.
pub async fn find_on_site(t: &Rc<Tab>, words: &str) -> Res<Value> { ensure(t).await?; t.eval(format!("__sz.site({})", json!(words)), 24000).await }
pub async fn locate(t: &Rc<Tab>, n: i64) -> Res<Value> { ensure(t).await?; let e = t.eval(format!("__sz.locate({n})"), 5000).await?; if e.is_null() { Err(format!("Element {n} is gone. Read the page again.")) } else { Ok(e) } }
/// Glides the cursor to a point. The page shows where Orb is about to act before it acts.
async fn glide(t: &Rc<Tab>, e: &Value) -> Res<()> { t.eval(format!("__sz.glide({:.2},{:.2})", e["x"].as_f64().unwrap_or(0.0), e["y"].as_f64().unwrap_or(0.0)), 5000).await.map(|_| ()) }
pub async fn tint(t: &Rc<Tab>) { if t.awake() && omnibox::is_web_url(&t.address()) { let _ = ensure(t).await; } }
pub async fn show(t: &Rc<Tab>, on: bool) { if t.awake() && omnibox::is_web_url(&t.address()) && ensure(t).await.is_ok() { let _ = t.eval(if on { "__sz.on()" } else { "__sz.off()" }.into(), 1500).await; } }

pub async fn click(t: &Rc<Tab>, n: i64) -> Res<()> {
    let e = locate(t, n).await?; glide(t, &e).await?; let e = locate(t, n).await?; t.eval("__sz.press()".into(), 3000).await?;
    if e["hit"] != true { t.eval(format!("__sz.refs[{n}].click()"), 5000).await?; return Ok(()) } // covered by something, such as a cookie banner
    for (kind, button, clicks) in [("mouseMoved", "none", 0), ("mousePressed", "left", 1), ("mouseReleased", "left", 1)] { t.cdp("Input.dispatchMouseEvent", json!({"type": kind, "x": e["x"], "y": e["y"], "button": button, "clickCount": clicks})).await?; } Ok(())
}
pub async fn type_text(t: &Rc<Tab>, n: i64, text: &str) -> Res<()> {
    let e = locate(t, n).await?; glide(t, &e).await?; t.eval(format!("__sz.press();__sz.focus({n})"), 3000).await?; if text.is_empty() { return key(t, "Backspace", 8, None).await }
    // a few pieces, so it reads as typing without costing real time
    let c: Vec<char> = text.chars().collect(); let mut first = true; for p in c.chunks(c.len().div_ceil(14)) { if !first { sleep(14).await } first = false; t.cdp("Input.insertText", json!({"text": p.iter().collect::<String>()})).await?; } Ok(())
}
pub async fn key(t: &Rc<Tab>, key: &str, code: u32, text: Option<&str>) -> Res<()> {
    let mut d = json!({"type": "keyDown", "key": key, "code": key, "windowsVirtualKeyCode": code}); if let Some(s) = text { d["text"] = s.into() } t.cdp("Input.dispatchKeyEvent", d).await?; t.cdp("Input.dispatchKeyEvent", json!({"type": "keyUp", "key": key, "code": key, "windowsVirtualKeyCode": code})).await.map(|_| ())
}
/// Picks from a list. None if there's no such choice.
pub async fn choose(t: &Rc<Tab>, n: i64, value: &str) -> Res<Option<String>> { let e = locate(t, n).await?; glide(t, &e).await?; Ok(t.eval(format!("__sz.press();__sz.choose({n},{})", json!(value)), 5000).await?.as_str().map(String::from)) }

pub struct Set { pub kind: String, pub name: String, pub rows: Vec<Map<String, Value>> }
/// Passed as text, which keeps the columns in the page's order.
pub async fn datasets(t: &Rc<Tab>) -> Res<Vec<Set>> {
    ensure(t).await?; let v = t.eval("JSON.stringify(__sz.sets())".into(), 10000).await?; let l: Vec<Value> = serde_json::from_str(v.as_str().unwrap_or("[]")).map_err(|e| e.to_string())?; let s = |v: &Value| v.as_str().unwrap_or("").to_string();
    Ok(l.iter().map(|x| Set { kind: s(&x["kind"]), name: s(&x["name"]), rows: x["rows"].as_array().into_iter().flatten().filter_map(|r| r.as_object().cloned()).collect() }).filter(|s| !s.rows.is_empty()).collect())
}

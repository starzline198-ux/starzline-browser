//! Joins Windows' memory figures to the engine's list of which process draws which tab.
use super::com::get;
use super::env;
use crate::core::{now, paths::log};
use crate::{app, exec, memory};
use serde::Serialize;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::Instant;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::Interface;

#[derive(Serialize)]
pub struct ProcRow { pub pid: u32, pub kind: &'static str, pub bytes: i64, pub cpu: f64, pub tabs: Vec<u32> }
#[derive(Default, Clone, Copy)]
pub struct TabRow { pub bytes: i64, pub shared: bool }
#[derive(Serialize, Clone)]
pub struct Sample { pub time: i64, pub bytes: i64, pub live: usize, pub suspended: usize }
#[derive(Default)]
pub struct Snapshot { pub total: i64, pub ram_total: i64, pub ram_available: i64, pub time: i64, pub processes: Vec<ProcRow>, pub tabs: HashMap<u32, TabRow> }

thread_local! { static SAMPLES: RefCell<Vec<Sample>> = const { RefCell::new(vec![]) }; static CPU: RefCell<HashMap<u32, i64>> = RefCell::new(HashMap::new()); static CPU_AT: Cell<Option<Instant>> = const { Cell::new(None) }; }
pub fn samples() -> Vec<Sample> { SAMPLES.with(|s| s.borrow().clone()) }

fn kind(k: COREWEBVIEW2_PROCESS_KIND) -> &'static str { match k { COREWEBVIEW2_PROCESS_KIND_BROWSER => "browser", COREWEBVIEW2_PROCESS_KIND_RENDERER => "renderer", COREWEBVIEW2_PROCESS_KIND_UTILITY => "utility", COREWEBVIEW2_PROCESS_KIND_SANDBOX_HELPER => "sandboxhelper", COREWEBVIEW2_PROCESS_KIND_GPU => "gpu", COREWEBVIEW2_PROCESS_KIND_PPAPI_PLUGIN => "ppapiplugin", COREWEBVIEW2_PROCESS_KIND_PPAPI_BROKER => "ppapibroker", _ => "helper" } }
/// The engine's processes: number, kind, and the tabs each one draws.
async fn engine() -> windows::core::Result<Vec<(u32, &'static str, Vec<u32>)>> {
    let Some(e) = env::current() else { return Ok(vec![]) }; let e: ICoreWebView2Environment13 = e.cast()?; let mut by_frame = HashMap::new(); for t in app::all_tabs() { if let Some(v) = t.core().and_then(|v| v.cast::<ICoreWebView2_20>().ok()) { by_frame.insert(get(|p| unsafe { v.FrameId(p) }), t.id); } }
    let Some(l) = ask!(GetProcessExtendedInfosCompletedHandler, |cb| e.GetProcessExtendedInfos(&cb))? else { return Ok(vec![]) }; let mut out = vec![];
    unsafe { for i in 0..get(|p| l.Count(p)) {
        let x = l.GetValueAtIndex(i)?; let p = x.ProcessInfo()?; let mut tabs = vec![]; let it = x.AssociatedFrameInfos()?.GetIterator()?;
        while super::com::yes(|p| it.HasCurrent(p)) { let mut f = it.GetCurrent()?; while let Ok(up) = f.cast::<ICoreWebView2FrameInfo2>().and_then(|f| f.ParentFrameInfo()) { f = up } if let Some(t) = by_frame.get(&get(|p| f.cast::<ICoreWebView2FrameInfo2>()?.FrameId(p))) && !tabs.contains(t) { tabs.push(*t) } if !super::com::yes(|p| it.MoveNext(p)) { break } }
        out.push((get(|q| p.ProcessId(q)) as u32, kind(get(|q| p.Kind(q))), tabs));
    } } Ok(out)
}

pub async fn measure(record: bool) -> Snapshot {
    let (ram_total, ram_available) = memory::system(); let mut s = Snapshot { ram_total, ram_available, time: now(), ..Default::default() }; let me = std::process::id(); let mut roots = vec![me]; let mut known = HashMap::new();
    match engine().await { Ok(l) => for (pid, kind, tabs) in l { if kind == "browser" { roots.push(pid) } known.insert(pid, (kind, tabs)); }, Err(e) => log(format!("Process list: {e}")) }
    let all = exec::background(memory::all).await.unwrap_or_default(); let gone = CPU_AT.replace(Some(Instant::now())).map(|t| t.elapsed().as_secs_f64() * 1e7); let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64; let mut cpu = HashMap::new();
    for p in memory::tree(&all, &roots) {
        let (kind, tabs) = known.remove(&p.pid).unwrap_or(("helper", vec![])); cpu.insert(p.pid, p.cpu); let used = CPU.with(|c| c.borrow().get(&p.pid).copied()).zip(gone).map_or(0.0, |(was, gone)| ((p.cpu - was) as f64 / gone / cores * 1000.0).round() / 10.0);
        for t in &tabs { let r = s.tabs.entry(*t).or_default(); r.bytes += p.private; r.shared |= tabs.len() > 1 } s.total += p.private; s.processes.push(ProcRow { pid: p.pid, kind: if p.pid == me { "app" } else { kind }, bytes: p.private, cpu: used, tabs });
    }
    CPU.with(|c| *c.borrow_mut() = cpu); s.processes.sort_by_key(|p| std::cmp::Reverse(p.bytes));
    if record { SAMPLES.with(|l| { let mut l = l.borrow_mut(); if l.last().is_some_and(|x| s.time - x.time < 1500) { return } let tabs = app::all_tabs(); let live = tabs.iter().filter(|t| t.awake()).count(); l.push(Sample { time: s.time, bytes: s.total, live, suspended: tabs.len() - live }); let n = l.len().saturating_sub(720); l.drain(..n); }) } s
}
/// Memory only this tab is using. 0 when its process is shared, because then we can't say how much is its own.
pub async fn own_bytes(id: u32) -> i64 { measure(false).await.tabs.get(&id).filter(|r| !r.shared).map_or(0, |r| r.bytes) }

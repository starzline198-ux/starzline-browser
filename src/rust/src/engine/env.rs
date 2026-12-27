//! The one engine every window and tab shares.
use super::com::{h, text};
use super::shield;
use crate::core::{paths, settings};
use crate::events::{Event, fire};
use crate::exec::{Give, later, spawn, within};
use crate::ui::theme;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{BrowserProcessExitedEventHandler, CoreWebView2CustomSchemeRegistration, CoreWebView2EnvironmentOptions};
use windows::Win32::Foundation::{E_ABORT, HWND};
use windows::core::{Interface, PCWSTR, Result};

type Env = ICoreWebView2Environment;
thread_local! {
    static ENV: RefCell<Option<Env>> = const { RefCell::new(None) };
    static STARTING: Cell<bool> = const { Cell::new(false) };
    static WAITING: RefCell<Vec<Give<Result<Env>>>> = const { RefCell::new(vec![]) };
    static READY: RefCell<HashSet<bool>> = RefCell::default();
}

/// The installed engine's version, or None if the PC doesn't have it.
pub fn runtime_version() -> Option<String> { let v = text(|p| unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), p) }); (!v.is_empty()).then_some(v) }
pub fn current() -> Option<Env> { ENV.with(|e| e.borrow().clone()) }

pub async fn environment() -> Result<Env> {
    if let Some(e) = current() { return Ok(e) }
    let (g, l) = later(); WAITING.with(|w| w.borrow_mut().push(g));
    if !STARTING.replace(true) {
        let r = create().await; STARTING.set(false);
        if let Ok(e) = &r { ENV.set(Some(e.clone())); READY.with(|r| r.borrow_mut().clear()) }
        for g in WAITING.take() { g.give(r.clone()) }
    }
    l.await.unwrap_or_else(|| Err(E_ABORT.into()))
}

async fn create() -> Result<Env> {
    // starting the engine holds everything up for a moment, so the window gets to appear first
    let (g, l) = later(); crate::exec::post(move || g.give(())); l.await;
    let scheme = CoreWebView2CustomSchemeRegistration::new("starzline".into());
    unsafe { scheme.set_treat_as_secure(true); scheme.set_has_authority_component(true); scheme.set_allowed_origins(vec!["starzline://*".into()]); }
    let o = CoreWebView2EnvironmentOptions::default();
    unsafe {
        // Chromium normally keeps one empty web process warm. Not doing so saves its memory.
        o.set_additional_browser_arguments("--disable-features=SpareRendererForSitePerProcess".into());
        o.set_scheme_registrations(vec![Some(scheme.into())]);
        o.set_are_browser_extensions_enabled(true); // Shield is delivered as a rules-only extension
        o.set_is_custom_crash_reporting_enabled(true); // crash dumps stay on this PC
    }
    let o: ICoreWebView2EnvironmentOptions = o.into(); let dir = h(&paths::engine().to_string_lossy());
    let e = ask!(CreateCoreWebView2EnvironmentCompletedHandler, |cb| CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &dir, &o, &cb))?.ok_or(windows::core::Error::from(E_ABORT))?;
    paths::mark("engine started"); let mut token = 0; let me = e.clone();
    let gone = BrowserProcessExitedEventHandler::create(Box::new(move |_, a| {
        if current().as_ref() != Some(&me) { return Ok(()) }
        if a.is_some_and(|a| super::com::get(|p| unsafe { a.BrowserProcessExitKind(p) }) == COREWEBVIEW2_BROWSER_PROCESS_EXIT_KIND_FAILED) { paths::log("Browser process ended unexpectedly") }
        mark_lost(); Ok(())
    }));
    unsafe { e.cast::<ICoreWebView2Environment5>()?.add_BrowserProcessExited(&gone, &mut token)?; }
    Ok(e)
}
/// Every web view is gone and must be made again. A view can notice before the engine says so.
pub fn mark_lost() { if ENV.take().is_some() { READY.with(|r| r.borrow_mut().clear()); fire(Event::EngineLost) } }

pub fn colour((r, g, b): (u8, u8, u8)) -> COREWEBVIEW2_COLOR { COREWEBVIEW2_COLOR { A: 255, R: r, G: g, B: b } }

/// `ours` is for our own pages, which have nothing to block and so don't wait for Shield.
pub async fn controller(window: HWND, private: bool, ours: bool) -> Result<(ICoreWebView2Controller, ICoreWebView2)> {
    let e: ICoreWebView2Environment10 = environment().await?.cast()?;
    let o = unsafe { e.CreateCoreWebView2ControllerOptions()? };
    unsafe {
        o.SetProfileName(&h(if private { "Private" } else { "Default" }))?; o.SetIsInPrivateModeEnabled(private)?;
        if let Ok(o) = o.cast::<ICoreWebView2ControllerOptions3>() { o.SetDefaultBackgroundColor(colour(theme::page_background(private)))? }
    }
    let c = ask!(CreateCoreWebView2ControllerCompletedHandler, |cb| e.CreateCoreWebView2ControllerWithOptions(window, &o, &cb))?.ok_or(windows::core::Error::from(E_ABORT))?;
    paths::mark("page view made"); let v = unsafe { c.CoreWebView2()? }; let p = profile(&v)?;
    if READY.with(|r| r.borrow_mut().insert(private)) { apply_settings(&p, private); if !private { spawn(async move { shield::sync(p.clone()).await; super::extensions::refresh(&p).await }) } }
    if !private && !ours && !shield::in_place() { within(3000, shield::settled()).await; paths::mark("Shield ready") }
    Ok((c, v))
}
pub fn profile(v: &ICoreWebView2) -> Result<ICoreWebView2Profile> { unsafe { v.cast::<ICoreWebView2_13>()?.Profile() } }

pub fn apply_settings(p: &ICoreWebView2Profile, private: bool) {
    let s = settings::cur();
    let track = if private { COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT } else { match s.tracking.as_str() { "off" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE, "basic" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC, "strict" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT, _ => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED } };
    let (pw, fill) = (!private && s.save_passwords, !private && s.autofill); drop(s);
    let folder = windows::core::HSTRING::from(crate::core::downloads::folder().as_os_str()); // the engine picks a free name by looking here
    let go = || -> Result<()> { unsafe {
        p.SetDefaultDownloadFolderPath(&folder)?;
        p.SetPreferredColorScheme(if private || theme::is_dark() { COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK } else { COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT })?;
        p.cast::<ICoreWebView2Profile3>()?.SetPreferredTrackingPreventionLevel(track)?;
        let six: ICoreWebView2Profile6 = p.cast()?; six.SetIsPasswordAutosaveEnabled(pw)?; six.SetIsGeneralAutofillEnabled(fill)
    } };
    if let Err(e) = go() { paths::log(format!("Applying settings: {e}")) }
}

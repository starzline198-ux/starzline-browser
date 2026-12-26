//! The puzzle button: what's installed, which ones are pinned beside it, and their pop-ups.
use super::gfx::{Rect, font};
use super::popup::{self, Place, Popup};
use super::surface::{El, act};
use super::window::Window;
use crate::ask;
use crate::core::paths::log;
use crate::engine::{com::{get, h, text}, env, extensions};
use crate::exec;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;

/// To the engine each of our tabs is a window of its own, so an extension's pop-up asking for "the tab in front" would be told about itself.
/// This answers with the tab the person is looking at. It runs only in pop-ups of extensions they added.
const FRONT: &str = r#"(() => {
  if (location.protocol !== "chrome-extension:" || !globalThis.chrome?.tabs?.query) return; const real = chrome.tabs.query.bind(chrome.tabs), url = URL_HERE;
  const front = async () => { const me = await chrome.tabs.getCurrent().catch(() => null), all = (await real({})).filter(t => t.id !== me?.id), same = all.filter(t => t.url === url); return (same.length ? same : all).sort((a, b) => (b.lastAccessed ?? 0) - (a.lastAccessed ?? 0)).slice(0, 1); };
  chrome.tabs.query = (what, done) => { const r = what?.active ? front() : real(what ?? {}); if (done) r.then(done); else return r; };
})()"#;
/// How big the pop-up wants to be, the way Chrome works it out: as wide as what's in it.
const SIZE: &str = "(() => { const d = document.documentElement, b = document.body; if (!b) return null; const w = d.style.width; d.style.width = 'max-content'; const x = Math.max(b.offsetWidth, b.getBoundingClientRect().right); d.style.width = w; const m = getComputedStyle(b); return [Math.ceil(x + parseFloat(m.marginRight)), Math.ceil(b.getBoundingClientRect().bottom + scrollY + parseFloat(m.marginBottom))]; })()";

impl Window {
    pub fn show_extensions(self: &Rc<Self>) {
        if self.minimized() || self.full() { return }
        let Some(p) = self.panel("Extensions", Place::Right, |ui, w| {
            let wide = 310.0; let p = ui.p; let mut y = 42.0; ui.line("Extensions", Rect::new(16.0, 14.0, 260.0, 20.0), font(14.0).bold(), p.text); ui.note("Extensions", Rect::new(16.0, 14.0, 260.0, 20.0)); let all: Vec<_> = extensions::installed().into_iter().filter(|x| x.on).collect();
            if w.private { y += ui.para("Extensions don't run in private windows.", 16.0, y, wide - 32.0, font(12.5).line(19.0), p.text2) + 14.0; return ui.want(wide, y) }
            if all.is_empty() { y += ui.para("None yet. You can copy the ones you have in Chrome, Edge or Brave from Settings, or add one you've downloaded.", 16.0, y, wide - 32.0, font(12.5).line(19.0), p.text2) + 10.0 }
            for x in all {
                let r = Rect::new(8.0, y, wide - 16.0, 38.0); y += 38.0; let (w1, id, opens) = (w.clone(), x.id.clone(), x.popup || x.options);
                ui.row(Rect { w: r.w - 36.0, ..r }, false, El { off: !opens, hand: opens, focusable: true, tip: if opens { String::new() } else { "This one works by itself".into() }, ..act(format!("x{}", x.id), x.name.clone(), move || w1.open_extension(&id)) });
                match &x.icon { Some(i) => ui.pen.picture(i, Rect::new(r.x + 10.0, r.y + 9.0, 20.0, 20.0), 1.0), None => ui.pen.icon("puzzle", Rect::new(r.x + 10.0, r.y, 20.0, r.h), 17.0, p.text2) } ui.line(&x.name, Rect::new(r.x + 42.0, r.y, r.w - 84.0, r.h), font(13.0), p.text);
                let (w1, id, on) = (w.clone(), x.id.clone(), !x.pinned); if opens { ui.icon_button(Rect::new(r.right() - 32.0, r.y + 4.0, 30.0, 30.0), if x.pinned { "pin-off" } else { "pin" }, 15.0, if x.pinned { p.accent_text } else { p.text2 }, El { tip: if on { "Show in the toolbar".into() } else { "Take off the toolbar".into() }, ..act(format!("pin{}", x.id), format!("{} {}", if on { "Pin" } else { "Unpin" }, x.name), move || { extensions::pin(&id, on); w1.layout(); popup::redraw_all() }) }) }
            }
            ui.pen.fill(Rect::new(16.0, y + 5.0, wide - 32.0, 1.0), 0.0, p.line); y += 11.0; let r = Rect::new(8.0, y, wide - 16.0, 34.0); let w1 = w.clone(); ui.row(r, false, El { hand: true, focusable: true, ..act("manage", "Manage extensions", move || { popup::close_all(); w1.open_internal("extensions") }) });
            ui.pen.icon("settings", Rect::new(r.x + 10.0, r.y, 20.0, r.h), 16.0, p.text2); ui.line("Manage extensions", Rect::new(r.x + 42.0, r.y, r.w - 50.0, r.h), font(13.0), p.text); ui.want(wide, y + 42.0)
        }) else { return }; p.show(); self.borrow_keys(Some(p));
    }

    /// Opens an extension's pop-up under its button, or its settings if it has no pop-up.
    pub fn open_extension(self: &Rc<Self>, id: &str) {
        let from = if self.surface().el(id).is_some() { id } else { "Extensions" }; let Some(url) = extensions::page(id, "popup") else { popup::close_all(); if let Some(u) = extensions::page(id, "options") { self.open_tab(Some(&u), true, None); } return };
        let size = Rc::new(Cell::new((240.0f32, 120.0f32))); let s = size.clone(); let Some(p) = self.panel(from, Place::Right, move |ui, _| { let (w, h) = s.get(); ui.want(w, h) }) else { return }; let view: Rc<RefCell<Option<ICoreWebView2Controller>>> = Rc::default();
        let (v1, me) = (view.clone(), Rc::downgrade(self)); p.on_closed(move || { if let Some(c) = v1.take() { let _ = unsafe { c.Close() }; } exec::post(move || if let Some(w) = me.upgrade() && super::input::focused().is_none() && !w.address.focused() { w.focus_page() }) }); p.show();
        let (w, front) = (self.clone(), self.active().map(|t| t.address()).unwrap_or_default());
        exec::spawn(async move { if let Err(e) = w.run_extension(&p, &view, &size, url, front).await { log(format!("Opening an extension's pop-up: {e}")); p.close(); w.toast("That extension's pop-up couldn't be opened.") } });
    }

    async fn run_extension(self: &Rc<Self>, p: &Rc<Popup>, view: &Rc<RefCell<Option<ICoreWebView2Controller>>>, size: &Cell<(f32, f32)>, url: String, front: String) -> windows::core::Result<()> {
        let (c, v) = env::controller(p.surface.hwnd(), false, true).await?; if !p.is_open() { return unsafe { c.Close() } } *view.borrow_mut() = Some(c.clone()); let home = url.split_inclusive('/').take(3).collect::<String>();
        let fit = { let (p, c) = (p.clone(), c.clone()); move |w: f32, h: f32| { let k = p.surface.scale(); let _ = unsafe { c.SetBounds(RECT { left: 0, top: 0, right: (w * k).ceil() as i32, bottom: (h * k).ceil() as i32 }) }; } };
        unsafe {
            let s = v.Settings()?; s.cast_and_shut()?; fit(size.get().0, size.get().1); let mut tk = 0;
            // links and pop-ups from here open as ordinary tabs, and nothing but the extension's own pages loads in this window
            let (me, q) = (Rc::downgrade(self), Rc::downgrade(p)); let go = Rc::new(move |u: String| { if let Some(p) = q.upgrade() { exec::post(move || p.close()) } if let Some(w) = me.upgrade() && (crate::core::omnibox::is_web_url(&u) || u.starts_with("chrome-extension://")) { w.open_tab(Some(&u), true, None); } });
            let g = go.clone(); v.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(move |_, a| { if let Some(a) = a { a.SetHandled(true)?; g(text(|p| a.Uri(p))) } Ok(()) })), &mut tk)?;
            let home = home.clone(); v.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, a| { if let Some(a) = a { let u = text(|p| a.Uri(p)); if !u.starts_with(&home) { a.SetCancel(true)?; go(u) } } Ok(()) })), &mut tk)?;
            let q = Rc::downgrade(p); v.add_WindowCloseRequested(&WindowCloseRequestedEventHandler::create(Box::new(move |_, _| { if let Some(p) = q.upgrade() { exec::post(move || p.close()) } Ok(()) })), &mut tk)?;
            let q = Rc::downgrade(p); c.add_AcceleratorKeyPressed(&AcceleratorKeyPressedEventHandler::create(Box::new(move |_, a| { if let Some(a) = a && get(|k| a.VirtualKey(k)) == VK_ESCAPE.0 as u32 && let Some(p) = q.upgrade() { a.SetHandled(true)?; exec::post(move || p.close()) } Ok(()) })), &mut tk)?;
        }
        let js = h(&FRONT.replace("URL_HERE", &serde_json::Value::from(front).to_string())); ask!(AddScriptToExecuteOnDocumentCreatedCompletedHandler, |cb| v.AddScriptToExecuteOnDocumentCreated(&js, &cb))?;
        unsafe { v.Navigate(&h(&url))?; c.SetIsVisible(true)?; c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)? } let js = h(SIZE); let mut wait = 60;
        // it can grow and shrink while it's open
        while p.is_open() && view.borrow().is_some() {
            if let Ok(r) = ask!(ExecuteScriptCompletedHandler, |cb| v.ExecuteScript(&js, &cb)) && let Ok((w, h)) = serde_json::from_str::<(f32, f32)>(&r) { let new = (w.clamp(60.0, 800.0), h.clamp(40.0, 600.0)); if h > 0.0 && new != size.replace(new) { fit(new.0, new.1); p.redraw() } }
            exec::sleep(wait).await; wait = (wait + 40).min(400);
        }
        Ok(())
    }
}
trait Shut { unsafe fn cast_and_shut(&self) -> windows::core::Result<()>; }
impl Shut for ICoreWebView2Settings { /** No way to reach the program from here. */ unsafe fn cast_and_shut(&self) -> windows::core::Result<()> { unsafe { self.SetAreHostObjectsAllowed(false)?; self.SetIsWebMessageEnabled(false)?; self.SetIsStatusBarEnabled(false) } } }

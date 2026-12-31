//! One tab: its page, its place in history, and putting it to sleep without losing anything.
use super::com::{get, h, text, yes};
use super::{bridge, env, measure, menu, pages};
use crate::core::{groups::Group, passwords, unlock, Res, accounts, commands, downloads, favicons::{self, Picture}, history, omnibox::{self, Resolved, host_of}, paths::{log, mark}, session::{self, NavEntry, SavedSplit, SavedTab}, settings, zoom};
use crate::exec::{self, later, post, spawn, within};
use crate::ui::{dialogs, split::Split, theme, window::Window};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Instant;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::core::Interface;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    /// Has a running page.
    Live,
    /// The page is still in memory but its scripts are paused and its memory may be trimmed. Instant to return to.
    Frozen,
    /// The page's process has been released. The address, back/forward list and scroll position are kept.
    Suspended,
    Crashed,
}
impl State { pub fn name(self) -> &'static str { match self { State::Live => "live", State::Frozen => "frozen", State::Suspended => "suspended", State::Crashed => "crashed" } } }

/// A question or notice shown under the toolbar for one tab.
pub struct Prompt {
    pub icon: &'static str,
    pub text: String,
    /// About the browser, not the page, so opening another page doesn't dismiss it.
    pub stays: bool,
    /// Label, what it does, and whether it's the main one.
    pub buttons: Vec<(&'static str, Rc<dyn Fn()>, bool)>,
    pub dismissed: Option<Rc<dyn Fn()>>,
}

pub struct Tab {
    pub id: u32,
    pub private: bool,
    me: Weak<Tab>,
    win: RefCell<Weak<Window>>,
    pub url: RefCell<String>,
    pub title: RefCell<String>,
    pub icon: RefCell<Option<Rc<Picture>>>, icon_from: RefCell<String>,
    pub pinned: Cell<bool>, pub loading: Cell<bool>, pub audible: Cell<bool>, pub muted: Cell<bool>, zoomed: Cell<f64>, pub opened_by_page: Cell<bool>, /** The tab this one was opened from. */ pub opener: Cell<u32>, /** Never set on a pinned tab. */ pub group: RefCell<Option<Rc<Group>>>, /** The two halves it is one of. */ pub split: RefCell<Option<Rc<Split>>>,
    pub state: Cell<State>,
    pub last_active: Cell<Instant>,
    /// Private working set of this tab's own processes, measured right before it was suspended. 0 if not measured.
    pub before: Cell<i64>,
    pub downloads: Cell<i32>,
    /// Camera or microphone allowed on this page.
    devices: Cell<bool>,
    pub prompts: RefCell<Vec<Rc<Prompt>>>,
    controller: RefCell<Option<ICoreWebView2Controller>>,
    core: RefCell<Option<ICoreWebView2>>,
    creating: Cell<bool>, waiting: RefCell<Vec<exec::Give<()>>>, watching: Cell<bool>,
    // Back/forward entries from before a suspension. The engine can't load these into a new view, so we step through them ourselves.
    back: RefCell<Vec<NavEntry>>, forward: RefCell<Vec<NavEntry>>, live: RefCell<Vec<NavEntry>>, live_index: Cell<usize>, reset_after_commit: Cell<bool>,
    revived: Cell<Option<Instant>>, restore_scroll: Cell<f64>, last_scroll: Cell<f64>, dirty: Cell<bool>, /** Whether the page asks for a name or password that Starzline has. */ pub signin: Cell<bool>, round: Cell<u32>, guessed: RefCell<Option<String>>, internal_ok: Cell<bool>, /// One of our own pages is opening here.
    pub arriving: Cell<bool>, typed: Cell<bool>, closed: Cell<bool>,
    frames: RefCell<Vec<ICoreWebView2Frame>>,
    /// The engine's name for the script that keeps copying and right-clicking working on chosen sites.
    freeing: RefCell<Option<String>>,
}

/// Runs apart from the page's own scripts, so sites can't see or change it. It only remembers whether something was typed and not submitted.
/// Asleep, these would miss messages, and they take the longest to come back. Maximum memory saving still puts them to sleep.
const CHAT: &[&str] = &["web.whatsapp.com", "messenger.com", "web.telegram.org", "discord.com", "app.slack.com", "teams.microsoft.com", "teams.live.com", "teams.cloud.microsoft", "messages.google.com", "chat.google.com", "web.snapchat.com"];
const WORLD: &str = "starzline";
const WATCH: &str = "(()=>{let d=false;addEventListener('input',e=>{if(e.isTrusted&&e.target&&e.target.type!=='range')d=true},true);addEventListener('submit',()=>{d=false},true);globalThis.__szDirty=()=>d})()";
/// The same watch for a page that started before it was in place, as happens on a slow PC. Anything already typed counts as unsent.
const WATCH_LATE: &str = "(()=>{if(typeof __szDirty==='function')return true;const t=e=>e&&(e.isContentEditable?!!e.innerText.trim():/^(INPUT|TEXTAREA)$/.test(e.tagName)&&!/^(hidden|button|submit|reset|image|checkbox|radio|range|color|file)$/.test(e.type)&&!!e.value);let a=document.activeElement;while(a&&a.shadowRoot&&a.shadowRoot.activeElement)a=a.shadowRoot.activeElement;let d=t(a)||[...document.querySelectorAll('input,textarea')].some(e=>t(e)&&e.value!==e.defaultValue);addEventListener('input',e=>{if(e.isTrusted&&e.target&&e.target.type!=='range')d=true},true);addEventListener('submit',()=>{d=false},true);globalThis.__szDirty=()=>d;return true})()";
/// Embedded pages (comment boxes, forms) can live in another process, so each is asked whether a field differs from how it was served.
const FRAME_TYPING: &str = "[...document.querySelectorAll('textarea,input,[contenteditable=true]')].some(e=>e.isContentEditable?e.textContent.trim()!=='':(e.tagName==='TEXTAREA'||/^(text|search|email|url|tel|number|password)$/.test(e.type))&&e.value!==e.defaultValue)";

fn is_ours(url: &str) -> bool { url.get(..10).is_some_and(|s| s.eq_ignore_ascii_case("starzline:")) }

thread_local! { static BAD: RefCell<std::collections::HashSet<String>> = RefCell::default(); }
/// Whether this site showed a certificate that isn't valid since Starzline was opened. Going on anyway doesn't make it safe, so it's remembered.
pub fn bad_certificate(host: &str) -> bool { BAD.with(|b| b.borrow().contains(host)) }

impl Tab {
    pub fn new(win: &Rc<Window>, private: bool) -> Rc<Self> {
        thread_local! { static NEXT: Cell<u32> = const { Cell::new(1) }; }
        let id = NEXT.get(); NEXT.set(id + 1);
        Rc::new_cyclic(|me| Self {
            id, private, me: me.clone(), win: RefCell::new(Rc::downgrade(win)), url: Default::default(), title: Default::default(), icon: Default::default(), icon_from: Default::default(), pinned: Cell::new(false), loading: Cell::new(false), audible: Cell::new(false), muted: Cell::new(false), zoomed: Cell::new(1.0), opened_by_page: Cell::new(false), opener: Cell::new(0), group: Default::default(), split: Default::default(),
            state: Cell::new(State::Suspended), last_active: Cell::new(Instant::now()), before: Cell::new(0), downloads: Cell::new(0), devices: Cell::new(false), prompts: Default::default(), controller: Default::default(), core: Default::default(),
            creating: Cell::new(false), waiting: Default::default(), watching: Cell::new(false), back: Default::default(), forward: Default::default(), live: Default::default(), live_index: Cell::new(0), reset_after_commit: Cell::new(false), revived: Cell::new(None), restore_scroll: Cell::new(0.0), last_scroll: Cell::new(0.0), dirty: Cell::new(false), signin: Cell::new(false), round: Cell::new(0),
            guessed: Default::default(), internal_ok: Cell::new(false), arriving: Cell::new(false), typed: Cell::new(false), closed: Cell::new(false), frames: Default::default(), freeing: Default::default(),
        })
    }
    fn rc(&self) -> Rc<Tab> { self.me.upgrade().expect("a tab in use is alive") }
    pub fn window(&self) -> Option<Rc<Window>> { self.win.borrow().upgrade() }
    /// Belongs to another window from now on. The page carries on as it was, without loading again.
    pub fn move_to(&self, w: &Rc<Window>) { *self.win.borrow_mut() = Rc::downgrade(w); if let Some(c) = self.controller() && let Err(e) = unsafe { c.SetParentWindow(w.hwnd()) } { log(format!("Moving a tab: {e}")) } }
    pub fn core(&self) -> Option<ICoreWebView2> { self.core.borrow().clone() }
    pub fn controller(&self) -> Option<ICoreWebView2Controller> { self.controller.borrow().clone() }
    pub fn awake(&self) -> bool { self.core.borrow().is_some() }
    pub fn address(&self) -> String { self.url.borrow().clone() }
    pub fn source(&self) -> String { self.core().map(|c| text(|p| unsafe { c.Source(p) })).unwrap_or_default() }
    fn heading(&self) -> String { self.core().map(|c| text(|p| unsafe { c.DocumentTitle(p) })).unwrap_or_default() }
    pub fn is_active(&self) -> bool { self.window().and_then(|w| w.active()).is_some_and(|t| t.id == self.id) }
    /// The tab that's shown next to this one, whenever this one is shown.
    pub fn mate(&self) -> Option<Rc<Tab>> { let s = self.split.borrow().clone()?; let (l, r) = (s.left.borrow().upgrade()?, s.right.borrow().upgrade()?); let o = if l.id == self.id { r } else { l }; (o.id != self.id && !o.closed.get() && Weak::ptr_eq(&self.win.borrow(), &o.win.borrow())).then_some(o) }
    /// On the screen, which also goes for the other half of a split view.
    pub fn is_shown(&self) -> bool { self.is_active() || self.mate().is_some_and(|m| m.is_active()) }
    pub fn is_in(&self, g: &Rc<Group>) -> bool { self.group.borrow().as_ref().is_some_and(|x| Rc::ptr_eq(x, g)) }
    /// In a group that only shows its name.
    pub fn folded(&self) -> bool { self.group.borrow().as_ref().is_some_and(|g| g.folded.get()) }
    pub fn is_internal(&self) -> bool { self.url.borrow().starts_with("starzline://") }
    pub fn display_title(&self) -> String {
        let t = self.title.borrow(); if !t.trim().is_empty() { return t.clone() }
        let u = self.url.borrow(); if u.is_empty() || *u == "about:blank" { "New tab".into() } else { omnibox::display(&u) }
    }
    fn notify(&self) { if !self.closed.get() && let Some(w) = self.window() { w.tab_changed(&self.rc()) } }
    /// After the engine's own callback has returned.
    fn soon(&self, f: impl FnOnce(&Rc<Tab>) + 'static) { let me = self.me.clone(); post(move || if let Some(t) = me.upgrade() && !t.closed.get() { f(&t) }); }

    // ---------- creating and showing the page ----------

    /// Makes sure there is a page view. With `navigate`, a new one goes to the tab's address.
    pub async fn ensure(self: &Rc<Self>, navigate: bool) -> Res<Option<ICoreWebView2>> {
        if let Some(c) = self.core() { return Ok(Some(c)) }
        if self.creating.get() { let (g, l) = later(); self.waiting.borrow_mut().push(g); l.await; return Ok(self.core()) }
        self.creating.set(true); let r = self.create(navigate).await; self.creating.set(false); drop(self.waiting.take()); r
    }
    async fn create(self: &Rc<Self>, navigate: bool) -> Res<Option<ICoreWebView2>> {
        let Some(mut w) = self.window() else { return Ok(None) };
        let (c, v) = loop { match env::controller(w.hwnd(), self.private, self.is_internal()).await {
            Ok(x) => break x, Err(_) if self.closed.get() => return Ok(None), // closed before its page was ready, which is nothing to complain about
            Err(e) => match self.window() { Some(n) if !Rc::ptr_eq(&n, &w) => w = n, _ => return Err(e.message()) } // the window it was in closed as it moved to another, so make it there
        } };
        if self.closed.get() { let _ = unsafe { c.Close() }; return Ok(None) }
        let w = match self.window() { Some(n) if !Rc::ptr_eq(&n, &w) => { unsafe { c.SetParentWindow(n.hwnd()) }.map_err(|e| e.message())?; n } _ => w }; // it may have moved while the page was being made
        *self.controller.borrow_mut() = Some(c.clone()); *self.core.borrow_mut() = Some(v.clone()); self.state.set(State::Live);
        if let Err(e) = self.attach(&c, &v) { log(format!("Setting up a tab: {e}")); self.drop_view(); self.state.set(State::Suspended); return Err(e.message()) }
        let _ = unsafe { c.SetIsVisible(false) }; w.place_web_view(self); if self.is_active() || self.is_shown() && w.shown().iter().any(|t| t.id == self.id) { self.show() }
        let me = self.clone(); let ready = async move { me.watch_typing().await };
        // the typing watch has to be in place before a website is; our own pages get it once they've loaded
        if self.is_internal() { spawn(ready) } else { within(1500, ready).await; } mark("typing watch in place");
        if navigate && !self.closed.get() && self.awake() { let url = self.address(); if !url.is_empty() { self.internal_ok.set(true); if let Err(e) = unsafe { v.Navigate(&h(&url)) } { self.loading.set(false); log(format!("Going to a page: {e}")) } } }
        self.notify(); Ok(self.core())
    }

    fn attach(&self, c: &ICoreWebView2Controller, v: &ICoreWebView2) -> windows::core::Result<()> { unsafe {
        let s = v.Settings()?;
        s.cast::<ICoreWebView2Settings>()?.SetAreHostObjectsAllowed(false)?;
        s.SetIsWebMessageEnabled(false)?; // switched on only for our own pages, when they start loading
        s.SetIsStatusBarEnabled(true)?; s.SetIsZoomControlEnabled(true)?; s.cast::<ICoreWebView2Settings5>()?.SetIsPinchZoomEnabled(true)?; s.cast::<ICoreWebView2Settings6>()?.SetIsSwipeNavigationEnabled(true)?;
        s.cast::<ICoreWebView2Settings8>()?.SetIsReputationCheckingRequired(true)?; // SmartScreen: phishing and malware warnings
        let (v4, v8, v11, v14, v15): (ICoreWebView2_4, ICoreWebView2_8, ICoreWebView2_11, ICoreWebView2_14, ICoreWebView2_15) = (v.cast()?, v.cast()?, v.cast()?, v.cast()?, v.cast()?);
        v8.SetIsMuted(self.muted.get())?;
        v.AddWebResourceRequestedFilter(&h("starzline://*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
        let mut tk = 0; let tk = &mut tk;
        // every handler holds a weak link, so a closed tab is freed even if the engine is slow to let go
        macro_rules! on { ($target:expr, $add:ident, $handler:ident, |$t:ident, $a:ident| $body:expr) => {{ let me = self.me.clone(); $target.$add(&$handler::create(Box::new(move |_, $a| { if let Some($t) = me.upgrade() && !$t.closed.get() { $body } Ok(()) })), tk)?; }} }
        on!(v, add_WebResourceRequested, WebResourceRequestedEventHandler, |t, a| if let Some(a) = a { pages::serve(&t, &a) });
        on!(v, add_WebMessageReceived, WebMessageReceivedEventHandler, |t, a| if let Some(a) = a { let from = text(|p| a.Source(p)); if from.starts_with("starzline://") { bridge::handle(&t, text(|p| a.WebMessageAsJson(p))) } });
        on!(v, add_NavigationStarting, NavigationStartingEventHandler, |t, a| if let Some(a) = a { t.on_starting(&a) });
        on!(v, add_FrameNavigationStarting, NavigationStartingEventHandler, |_t, a| if let Some(a) = a && is_ours(&text(|p| a.Uri(p))) { let _ = a.SetCancel(true); });
        on!(v, add_ContentLoading, ContentLoadingEventHandler, |t, a| if let Some(a) = a { t.on_content(yes(|p| a.IsErrorPage(p))) });
        on!(v, add_NavigationCompleted, NavigationCompletedEventHandler, |t, a| if let Some(a) = a { t.on_completed(yes(|p| a.IsSuccess(p)), get(|p| a.WebErrorStatus(p))) });
        on!(v, add_SourceChanged, SourceChangedEventHandler, |t, a| {
            let u = t.source(); *t.url.borrow_mut() = u.clone(); if t.is_internal() { *t.icon.borrow_mut() = None }
            if a.is_some_and(|a| !yes(|p| a.IsNewDocument(p))) && !t.private { history::add(&u, &t.heading(), false) }
            t.notify(); session::changed()
        });
        on!(v, add_HistoryChanged, HistoryChangedEventHandler, |t, _a| spawn(async move { t.read_nav().await; t.notify() }));
        on!(v, add_DocumentTitleChanged, DocumentTitleChangedEventHandler, |t, _a| { let n = t.heading(); if !t.private { history::set_title(&t.source(), &n) } *t.title.borrow_mut() = n; t.notify(); session::changed() });
        on!(v15, add_FaviconChanged, FaviconChangedEventHandler, |t, _a| spawn(async move { t.read_icon().await }));
        on!(v8, add_IsDocumentPlayingAudioChanged, IsDocumentPlayingAudioChangedEventHandler, |t, _a| { let v = t.core().and_then(|c| c.cast::<ICoreWebView2_8>().ok()); t.audible.set(v.is_some_and(|v| yes(|p| v.IsDocumentPlayingAudio(p)))); t.notify() });
        on!(v8, add_IsMutedChanged, IsMutedChangedEventHandler, |t, _a| { if let Some(v) = t.core().and_then(|c| c.cast::<ICoreWebView2_8>().ok()) { t.muted.set(yes(|p| v.IsMuted(p))) } t.notify() });
        on!(v, add_NewWindowRequested, NewWindowRequestedEventHandler, |t, a| if let Some(a) = a { t.on_new_window(a) });
        on!(v, add_WindowCloseRequested, WindowCloseRequestedEventHandler, |t, _a| t.soon(|t| if let Some(w) = t.window() { w.close_tab(t, false) }));
        on!(v, add_ContainsFullScreenElementChanged, ContainsFullScreenElementChangedEventHandler, |t, _a| if t.is_shown() && let (Some(w), Some(c)) = (t.window(), t.core()) { if !t.is_active() { w.turn_to(&t) } w.page_fullscreen(yes(|p| c.ContainsFullScreenElement(p))) });
        on!(v4, add_DownloadStarting, DownloadStartingEventHandler, |t, a| if let Some(a) = a { t.on_download(a) });
        on!(v, add_PermissionRequested, PermissionRequestedEventHandler, |t, a| if let Some(a) = a { t.on_permission(a) });
        // the engine shows its own warning page; we only colour the address bar
        on!(v14, add_ServerCertificateErrorDetected, ServerCertificateErrorDetectedEventHandler, |t, a| if let Some(a) = a { BAD.with(|b| b.borrow_mut().insert(host_of(&text(|p| a.RequestUri(p))))); t.soon(|t| t.notify()) });
        on!(v, add_ProcessFailed, ProcessFailedEventHandler, |t, a| if let Some(a) = a { t.on_failed(&a) });
        on!(v11, add_ContextMenuRequested, ContextMenuRequestedEventHandler, |t, a| if let Some(a) = a && let Err(e) = menu::customise(&t, &a) { log(format!("Page menu: {e}")) });
        on!(v4, add_FrameCreated, FrameCreatedEventHandler, |t, a| if let Some(f) = a.and_then(|a| a.Frame().ok()) { t.keep_frame(f) });
        self.zoomed.set(1.0); // what a new view starts with
        on!(c, add_ZoomFactorChanged, ZoomFactorChangedEventHandler, |t, _a| t.soon(|t| { let Some(c) = t.controller() else { return }; let now = get(|p| c.ZoomFactor(p)); if (now - t.zoomed.get()).abs() > 0.001 { zoom::save(&t.source(), t.private, now) } })); // Ctrl and the mouse wheel
        on!(c, add_AcceleratorKeyPressed, AcceleratorKeyPressedEventHandler, |t, a| if let Some(a) = a {
            let k = get(|p| a.KeyEventKind(p));
            if k == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && get(|p| a.VirtualKey(p)) == 0x1B { t.soon(|_| crate::ui::panels::drop_offer()) }
            if (k == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN || k == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN) && let Some(cmd) = commands::matching(get(|p| a.VirtualKey(p)) as u16) && !(cmd == "stop" && !t.loading.get()) {
                let _ = a.SetHandled(true); t.soon(move |t| if let Some(w) = t.window() { w.run(&cmd) })
            }
        });
        on!(c, add_GotFocus, FocusChangedEventHandler, |t, _a| if let Some(w) = t.window() { w.web_got_focus(); if !t.is_active() { t.soon(|t| if !t.is_active() && t.is_shown() && let Some(w) = t.window() { w.turn_to(t) }) } });
        on!(c, add_MoveFocusRequested, MoveFocusRequestedEventHandler, |t, a| if let Some(a) = a { let _ = a.SetHandled(true); let end = get(|p| a.Reason(p)) == COREWEBVIEW2_MOVE_FOCUS_REASON_PREVIOUS; t.soon(move |t| if let Some(w) = t.window() { w.focus_chrome(end) }) });
        Ok(())
    } }

    pub fn show(&self) {
        self.last_active.set(Instant::now()); let (Some(c), Some(v)) = (self.controller(), self.core()) else { return };
        let go = || -> windows::core::Result<()> { unsafe {
            if self.state.get() == State::Frozen { v.cast::<ICoreWebView2_3>()?.Resume()?; self.state.set(State::Live) }
            v.cast::<ICoreWebView2_19>()?.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL)?; c.SetIsVisible(true)
        } };
        if go().is_err() { return env::mark_lost() }
        self.notify();
    }
    pub fn hide(&self) { self.last_active.set(Instant::now()); if let Some(c) = self.controller() && unsafe { c.SetIsVisible(false) }.is_err() { env::mark_lost() } }
    pub fn focus(&self) { if let Some(c) = self.controller() { let _ = unsafe { c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) }; } }
    pub fn set_muted(&self, m: bool) { self.muted.set(m); if let Some(v) = self.core().and_then(|c| c.cast::<ICoreWebView2_8>().ok()) { let _ = unsafe { v.SetIsMuted(m) }; } }

    // ---------- navigation ----------

    pub fn go(&self, r: Resolved, typed: bool) { *self.guessed.borrow_mut() = r.guessed.then(|| r.url.clone()); self.typed.set(typed); self.navigate(&r.url) }
    pub fn navigate(&self, url: &str) {
        let fresh = !self.awake();
        if matches!(self.state.get(), State::Suspended | State::Crashed) {
            self.restore_scroll.set(0.0); let old = self.address();
            if !old.is_empty() && old != url { self.back.borrow_mut().push(NavEntry { url: old, title: self.title.borrow().clone() }); self.forward.borrow_mut().clear() }
        }
        if fresh { *self.url.borrow_mut() = url.into(); self.title.borrow_mut().clear(); *self.icon.borrow_mut() = None }
        let frozen = self.state.get() == State::Frozen; if !frozen { self.state.set(State::Live) } self.loading.set(true); self.page_left(); self.notify();
        let (me, url) = (self.rc(), url.to_string());
        spawn(async move {
            match me.ensure(false).await {
                Ok(Some(c)) => { if frozen { me.show() } me.internal_ok.set(true); if unsafe { c.Navigate(&h(&url)) }.is_err() { me.internal_ok.set(false); me.loading.set(false); me.notify() } }
                Ok(None) => {}
                Err(e) => { me.loading.set(false); me.state.set(State::Suspended); me.notify(); if let Some(w) = me.window() { w.engine_failed(e) } }
            }
        });
    }

    fn on_starting(&self, a: &ICoreWebView2NavigationStartingEventArgs) {
        let uri = text(|p| unsafe { a.Uri(p) }); let ours = is_ours(&uri);
        // websites can't send you to browser pages; only the browser itself, or one of its own pages, can
        if ours && !self.internal_ok.get() && !self.source().starts_with("starzline://") { let _ = unsafe { a.SetCancel(true) }; return }
        self.internal_ok.set(false); self.arriving.set(ours);
        let set = self.core().map(|c| unsafe { c.Settings().and_then(|s| s.SetIsWebMessageEnabled(ours)) });
        if !ours && !matches!(set, Some(Ok(()))) { let _ = unsafe { a.SetCancel(true) }; return } // never load a site while the door to the program might be open
        if !yes(|p| unsafe { a.IsRedirected(p) }) { self.devices.set(false) }
        let go: Vec<_> = self.prompts.borrow().iter().filter(|p| !p.stays).cloned().collect(); for p in go { self.dismiss(&p) }
        self.loading.set(true); self.page_left(); self.notify();
    }
    /// Shows the page at the size kept for its site.
    pub fn fit_zoom(&self) { let Some(c) = self.controller() else { return }; let z = zoom::of(&self.source(), self.private); if (z - self.zoomed.replace(z)).abs() > 0.001 || (get(|p| unsafe { c.ZoomFactor(p) }) - z).abs() > 0.001 { let _ = unsafe { c.SetZoomFactor(z) }; } }
    /// Up, down, or back to the usual size.
    pub fn zoom(&self, up: Option<bool>) { let u = self.address(); zoom::save(&u, self.private, up.map_or_else(zoom::usual, |up| zoom::next(zoom::of(&u, self.private), up))) }
    fn on_content(&self, error: bool) {
        mark("page began"); self.fit_zoom();
        // pages that set no background expect white
        let bg = if self.is_internal() { theme::page_background(self.private) } else { (255, 255, 255) };
        if let Some(c) = self.controller().and_then(|c| c.cast::<ICoreWebView2Controller2>().ok()) { let _ = unsafe { c.SetDefaultBackgroundColor(env::colour(bg)) }; }
        if !error && !self.private { history::add(&self.source(), &self.heading(), self.typed.get()) } self.typed.set(false);
        if self.reset_after_commit.replace(false) { let me = self.rc(); spawn(async move { let _ = me.cdp("Page.resetNavigationHistory", json!({})).await; me.read_nav().await; me.notify() }) }
    }
    fn on_completed(&self, ok: bool, status: COREWEBVIEW2_WEB_ERROR_STATUS) {
        mark("page finished"); self.loading.set(false); let g = self.guessed.take();
        if !ok && let Some(rest) = g.as_deref().and_then(|g| g.strip_prefix("https://")) && [COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT, COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED, COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET, COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT, COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE].contains(&status) {
            if let Some(c) = self.core() { let _ = unsafe { c.Navigate(&h(&format!("http://{rest}"))) }; } return // typed without a scheme, and the site has no https
        }
        if ok { self.notice_account(); self.watch_signin(); let me = self.rc(); spawn(async move { for _ in 0..3 { if !me.awake() || me.closed.get() || me.loading.get() || me.eval(WATCH_LATE.into(), 6000).await.is_ok() { return } crate::exec::sleep(1500).await } }) }
        let y = self.restore_scroll.get();
        if ok && y > 0.0 { self.restore_scroll.set(0.0); if let Some(c) = self.core() { let _ = unsafe { c.ExecuteScript(&h(&format!("scrollTo({{top:{y:.0},behavior:'instant'}})")), None) }; } }
        self.notify(); session::changed();
    }

    pub fn reload(&self, hard: bool) {
        let Some(c) = self.core() else { if self.state.get() == State::Crashed { self.state.set(State::Suspended) } if let Some(w) = self.window() { w.activate(&self.rc()) } return };
        if hard { let me = self.rc(); spawn(async move { let _ = me.cdp("Page.reload", json!({"ignoreCache": true})).await; }) } else { let _ = unsafe { c.Reload() }; }
    }
    pub fn stop(&self) { if let Some(c) = self.core() { let _ = unsafe { c.Stop() }; } }
    fn can(&self, back: bool) -> bool { self.core().is_some_and(|c| yes(|p| unsafe { if back { c.CanGoBack(p) } else { c.CanGoForward(p) } })) }
    pub fn can_back(&self) -> bool { self.can(true) || !self.back.borrow().is_empty() }
    pub fn can_forward(&self) -> bool { self.can(false) || !self.forward.borrow().is_empty() }
    pub fn go_back(&self) { if self.can(true) { if let Some(c) = self.core() { let _ = unsafe { c.GoBack() }; } } else if !self.back.borrow().is_empty() { self.step(-1) } }
    pub fn go_forward(&self) { if self.can(false) { if let Some(c) = self.core() { let _ = unsafe { c.GoForward() }; } } else if !self.forward.borrow().is_empty() { self.step(1) } }
    fn step(&self, by: isize) {
        let (all, i) = self.full_nav(); let Some(t) = i.checked_add_signed(by).filter(|t| *t < all.len()) else { return };
        *self.back.borrow_mut() = all[..t].to_vec(); *self.forward.borrow_mut() = all[t + 1..].to_vec(); *self.live.borrow_mut() = vec![all[t].clone()]; self.live_index.set(0);
        let Some(c) = self.core() else { *self.url.borrow_mut() = all[t].url.clone(); *self.title.borrow_mut() = all[t].title.clone(); if let Some(w) = self.window() { w.activate(&self.rc()) } return };
        self.reset_after_commit.set(true); self.internal_ok.set(true); let _ = unsafe { c.Navigate(&h(&all[t].url)) };
    }
    /// The whole back/forward list, from before and since the last suspension, and where we are in it.
    fn full_nav(&self) -> (Vec<NavEntry>, usize) {
        let live = self.live.borrow(); let (mid, i) = if live.is_empty() { (vec![NavEntry { url: self.address(), title: self.title.borrow().clone() }], 0) } else { (live.clone(), self.live_index.get()) };
        let back = self.back.borrow(); let at = back.len() + i; ([&back[..], &mid, &self.forward.borrow()].concat(), at)
    }
    async fn read_nav(&self) {
        if !self.awake() || self.reset_after_commit.get() { return }
        let Ok(j) = self.cdp("Page.getNavigationHistory", json!({})).await else { return };
        let s = |v: &Value| v.as_str().unwrap_or("").to_string(); let list: Vec<NavEntry> = j["entries"].as_array().into_iter().flatten().map(|x| NavEntry { url: s(&x["url"]), title: s(&x["title"]) }).collect();
        let i = j["currentIndex"].as_u64().unwrap_or(0) as usize; if self.reset_after_commit.get() || i >= list.len() { return }
        if list.len() > 1 && (i > 0 || self.live.borrow().len() > 1) { self.forward.borrow_mut().clear() } // went somewhere new after coming back, so the old forward list no longer applies
        *self.live.borrow_mut() = list; self.live_index.set(i);
    }

    // ---------- talking to the page ----------

    /// One command of the engine's own debugging protocol, which works without opening a port.
    pub async fn cdp(&self, method: &str, args: Value) -> Res<Value> {
        let c = self.core().ok_or("The page isn't open.")?; let (m, a) = (h(method), h(&args.to_string()));
        let r = ask!(CallDevToolsProtocolMethodCompletedHandler, |cb| c.CallDevToolsProtocolMethod(&m, &a, &cb)).map_err(|e| e.message())?; serde_json::from_str(&r).map_err(|e| e.to_string())
    }
    /// Runs script in our isolated world of the top frame, where page scripts can't interfere.
    pub async fn eval(self: &Rc<Self>, js: String, ms: u32) -> Res<Value> {
        let me = self.clone(); let slow = || "The page didn't respond.".to_string();
        within(ms, async move {
            let tree = me.cdp("Page.getFrameTree", json!({})).await?; let w = me.cdp("Page.createIsolatedWorld", json!({"frameId": tree["frameTree"]["frame"]["id"], "worldName": WORLD})).await?;
            let r = me.cdp("Runtime.evaluate", json!({"expression": js, "contextId": w["executionContextId"], "returnByValue": true, "awaitPromise": true})).await?;
            if let Some(e) = r.get("exceptionDetails") { return Err(e["exception"]["description"].as_str().unwrap_or("script failed").into()) }
            Ok(r["result"]["value"].clone())
        }).await.unwrap_or_else(|| Err(slow()))
    }

    // ---------- saving memory ----------

    /// Why this tab must be left running, or None if it can be put to sleep. `manual` is when someone asked for it by hand.
    pub fn busy(&self, manual: bool) -> Option<&'static str> {
        if !self.awake() { return Some("Already suspended") }
        if self.is_shown() { return Some("You're looking at it") }
        if self.audible.get() && !self.muted.get() { return Some("Playing sound") }
        if self.downloads.get() > 0 { return Some("Downloading") }
        if self.devices.get() { return Some("Using your camera or microphone") }
        if self.creating.get() || self.loading.get() { return Some("Still loading") }
        if !self.prompts.borrow().is_empty() { return Some("Waiting for your answer") }
        if manual { return None }
        let s = settings::cur(); if self.pinned.get() && !s.suspend_pinned && s.memory_mode != "maximum" { return Some("Pinned") }
        let host = host_of(&self.url.borrow()); if s.never_suspend.iter().any(|x| host == *x || host.ends_with(&format!(".{x}"))) { return Some("On your keep-awake list") }
        if s.memory_mode != "maximum" && CHAT.iter().any(|x| host == *x || host.ends_with(&format!(".{x}"))) { return Some("Waiting for messages") }
        None
    }

    fn keep_frame(self: &Rc<Self>, f: ICoreWebView2Frame) {
        let mut tk = 0; let me = self.me.clone(); let same = f.clone();
        let gone = FrameDestroyedEventHandler::create(Box::new(move |_, _| { if let Some(t) = me.upgrade() { t.frames.borrow_mut().retain(|x| *x != same) } Ok(()) })); let _ = unsafe { f.add_Destroyed(&gone, &mut tk) };
        if let Ok(f7) = f.cast::<ICoreWebView2Frame7>() { let me = self.me.clone(); let child = FrameChildFrameCreatedEventHandler::create(Box::new(move |_, a| { if let (Some(t), Some(f)) = (me.upgrade(), a.and_then(|a| unsafe { a.Frame() }.ok())) { t.keep_frame(f) } Ok(()) })); let _ = unsafe { f7.add_FrameCreated(&child, &mut tk) }; }
        self.frames.borrow_mut().push(f);
    }
    /// None means a frame didn't answer, so it isn't known.
    async fn frames_typed(&self) -> Option<bool> {
        for f in self.frames.borrow().clone() {
            if yes(|p| unsafe { f.IsDestroyed(p) }) { continue } let Ok(f2) = f.cast::<ICoreWebView2Frame2>() else { return None }; let js = h(FRAME_TYPING);
            match within(1500, async move { ask!(ExecuteScriptCompletedHandler, |cb| f2.ExecuteScript(&js, &cb)) }).await { Some(Ok(r)) => if r == "true" { return Some(true) }, _ => if !yes(|p| unsafe { f.IsDestroyed(p) }) { return None } }
        }
        Some(false)
    }
    async fn watch_typing(&self) {
        if self.cdp("Page.enable", json!({})).await.is_ok() && self.cdp("Page.addScriptToEvaluateOnNewDocument", json!({"source": WATCH, "worldName": WORLD})).await.is_ok() { self.watching.set(true) }
        self.free_copying().await
    }
    /// Has the next pages opened here keep copying and right-clicking working on the chosen sites. Nothing is added to pages when none are chosen.
    async fn free_copying(&self) {
        let old = self.freeing.take(); if let Some(id) = old { let _ = self.cdp("Page.removeScriptToEvaluateOnNewDocument", json!({"identifier": id})).await; }
        let l = unlock::sites(self.private); if l.is_empty() { return } if let Ok(v) = self.cdp("Page.addScriptToEvaluateOnNewDocument", json!({"source": unlock::script(&l), "worldName": WORLD})).await { *self.freeing.borrow_mut() = v["identifier"].as_str().map(str::to_string) }
    }
    /// The list of those sites changed. The page that's open follows without loading again, so nothing typed on it is lost.
    pub fn copying_changed(&self) {
        if !self.awake() { return } let me = self.rc(); spawn(async move { me.free_copying().await; if !me.is_internal() && me.state.get() == State::Live { let on = unlock::on(&me.source(), me.private); let _ = me.eval(unlock::now(on), 3000).await; } })
    }
    /// Notes the scroll position and whether there is unsent typing. False means "couldn't tell", which counts as busy.
    pub async fn capture(self: &Rc<Self>) -> bool {
        if self.state.get() == State::Frozen { return true } // captured on the way into freezing; the page can't have changed since
        let Ok(v) = self.eval("({y:scrollY,d:typeof __szDirty==='function'?__szDirty():null})".into(), 2000).await else { return false };
        let Some(mut typed) = v["d"].as_bool() else { return false }; // not being watched: can't tell
        if !typed { let Some(t) = self.frames_typed().await else { return false }; typed = t }
        self.last_scroll.set(v["y"].as_f64().unwrap_or(0.0)); self.dirty.set(typed); self.read_nav().await; true
    }
    pub fn unsent_typing(&self) -> bool { self.dirty.get() }

    pub async fn freeze(self: &Rc<Self>) -> bool {
        if self.state.get() != State::Live || self.busy(false).is_some() || !self.capture().await || self.busy(false).is_some() { return false }
        let Some(c) = self.core() else { return false }; let (Ok(c3), Ok(c19)) = (c.cast::<ICoreWebView2_3>(), c.cast::<ICoreWebView2_19>()) else { return false };
        if !matches!(ask!(TrySuspendCompletedHandler, |cb| c3.TrySuspend(&cb)), Ok(true)) || !self.awake() { return false }
        self.state.set(State::Frozen); if self.is_shown() { self.show(); return false }
        let _ = unsafe { c19.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW) }; self.notify(); true
    }
    /// Releases the page's process and keeps everything needed to bring it back.
    pub async fn suspend(self: &Rc<Self>, manual: bool, discard_typing: bool) -> bool {
        if self.busy(manual).is_some() || !self.capture().await || self.dirty.get() && !discard_typing { return false }
        let bytes = measure::own_bytes(self.id).await;
        if self.busy(manual).is_some() { return false } // things may have changed while we measured
        self.before.set(bytes); self.release(State::Suspended); true
    }
    fn release(&self, to: State) {
        let (all, i) = self.full_nav();
        if let Some(e) = all.get(i) { *self.url.borrow_mut() = e.url.clone(); *self.back.borrow_mut() = all[..i].to_vec(); *self.forward.borrow_mut() = all[i + 1..].to_vec() }
        self.live.borrow_mut().clear(); self.live_index.set(0); self.restore_scroll.set(self.last_scroll.get());
        self.drop_view(); self.state.set(to); self.loading.set(false); self.audible.set(false); self.notify(); session::changed();
    }
    fn drop_view(&self) { self.core.take(); self.dirty.set(false); self.watching.set(false); self.frames.take(); self.freeing.take(); if let Some(c) = self.controller.take() { let _ = unsafe { c.Close() }; } }
    /// The engine died under us: keep the tab, drop the dead view.
    pub fn engine_lost(&self) { if self.controller.borrow().is_some() { self.release(State::Suspended) } }
    pub fn dispose(&self) { for p in self.prompts.take() { if let Some(f) = &p.dismissed { f() } } self.closed.set(true); self.drop_view() }

    // ---------- saving and restoring across launches ----------

    pub fn save(&self) -> SavedTab {
        let (all, i) = self.full_nav(); let from = i.saturating_sub(25);
        SavedTab { url: self.address(), title: self.title.borrow().clone(), pinned: self.pinned.get(), muted: self.muted.get(), nav: all[from..].iter().take(50).cloned().collect(), index: (i - from) as i32, scroll: if self.state.get() == State::Suspended { self.restore_scroll.get() } else { self.last_scroll.get() }, group: self.group.borrow().as_ref().map(|g| g.save()), split: self.mate().and(self.split.borrow().as_ref().map(|s| SavedSplit { id: s.id.clone(), right: s.is_right(self), share: s.share.get() as f64 })) }
    }
    pub fn restore(&self, t: &SavedTab) {
        *self.url.borrow_mut() = t.url.clone(); *self.title.borrow_mut() = t.title.clone(); self.pinned.set(t.pinned); self.muted.set(t.muted); self.restore_scroll.set(t.scroll); *self.icon.borrow_mut() = favicons::get(&t.url);
        if let Ok(i) = usize::try_from(t.index) && i < t.nav.len() { *self.back.borrow_mut() = t.nav[..i].to_vec(); *self.forward.borrow_mut() = t.nav[i + 1..].to_vec() }
    }

    // ---------- things pages ask for ----------

    fn page_left(&self) { self.signin.set(false); self.round.set(self.round.get() + 1); if self.is_active() { self.soon(|_| crate::ui::panels::drop_offer()) } }
    fn may_fill(&self) -> bool { let u = self.source(); !self.private && !bad_certificate(&host_of(&u)) && !passwords::users(&u).is_empty() }
    /// Offers a saved sign-in when the page asks for one. Pages with nothing saved aren't looked at.
    fn watch_signin(&self) {
        let n = self.round.get() + 1; self.round.set(n); self.signin.set(false); if !self.may_fill() { return } let me = self.rc();
        spawn(async move { let mut asked = false; for i in 0..400 {
            crate::exec::sleep(if i < 8 { 700 } else { 2500 }).await; if me.closed.get() || !me.awake() || me.round.get() != n { return } if !me.is_active() { continue }
            let there = me.may_fill() && me.eval(passwords::look(), 3000).await.is_ok_and(|v| v == true); if me.round.get() != n { return } if me.signin.replace(there) != there { me.notify() }
            if !there { if asked { crate::ui::panels::drop_offer() } asked = false } else if !asked && let Some(w) = me.window() && w.may_offer() { asked = true; w.show_signins(false) }
        } })
    }
    /// Fills in the sign-in someone has just picked. The page is asked which site it is once more, inside the same step that types.
    pub fn sign_in(&self, user: String) {
        let me = self.rc(); let u = self.source(); if !self.may_fill() { return } let (Some(site), Some(secret)) = (passwords::site(&u), passwords::secret(&u, &user)) else { return };
        spawn(async move { if !me.eval(passwords::fill(&site, &user, &secret), 4000).await.is_ok_and(|v| v == true) && let Some(w) = me.window() { w.toast("The page moved on before it could be filled in.") } })
    }
    /// Keeps the list of Google accounts right, from the account button on Google's own pages.
    fn notice_account(&self) {
        let url = self.source(); if self.private || !accounts::shows_account(&url) { return } let me = self.rc();
        spawn(async move { for wait in [900, 3500] {
            crate::exec::sleep(wait).await; if me.closed.get() || me.state.get() != State::Live || host_of(&me.source()) != host_of(&url) { return }
            let Ok(v) = me.eval(accounts::LOOK.into(), 3000).await else { continue };
            if v["out"] == true { return accounts::clear() }
            let Some(email) = v["email"].as_str() else { continue }; let at = accounts::picture_url(v["picture"].as_str().unwrap_or("")).filter(|u| !accounts::has_picture(email, u));
            let pic = match at { Some(u) => me.fetch_icon(&u).await.map(|b| (b, u)), None => None }; accounts::seen(email, v["name"].as_str().unwrap_or(""), pic);
            // no answer, or an empty one, leaves the list as it is
            let Ok(v) = me.eval(accounts::EVERYONE.into(), 6000).await else { return }; let mut l = vec![];
            for a in v.as_array().into_iter().flatten() {
                let g = |k: &str| a[k].as_str().unwrap_or("").to_string(); let at = accounts::picture_url(&g("picture")).filter(|u| !accounts::has_picture(&g("email"), u)); let pic = match at { Some(u) => me.fetch_icon(&u).await.map(|b| (b, u)), None => None }; l.push((g("email"), g("name"), pic))
            }
            if !me.closed.get() && accounts::shows_account(&me.source()) { accounts::also(l) } return
        } })
    }
    async fn read_icon(self: &Rc<Self>) {
        let Some(v) = self.core().and_then(|c| c.cast::<ICoreWebView2_15>().ok()) else { return }; let url = self.source();
        let from = text(|p| unsafe { v.FaviconUri(p) }); if from.is_empty() { self.icon_from.take(); *self.icon.borrow_mut() = favicons::get(&url); return self.notify() }
        let Ok(Some(s)) = ask!(GetFaviconCompletedHandler, |cb| v.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &cb)) else { return };
        if host_of(&self.source()) != host_of(&url) { return }
        let mut png = vec![]; let mut buf = [0u8; 8192];
        loop { let mut n = 0; let r = unsafe { s.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut n)) }; if r.is_err() || n == 0 || png.len() > 1 << 20 { break } png.extend_from_slice(&buf[..n as usize]) }
        // The engine's own copy is only 16 pixels wide. It does until the sharp one is here, unless we already have a better one.
        let had = favicons::get(&url).filter(|p| p.w > 16); let quick = had.clone().or_else(|| favicons::decode(&png, favicons::screen()).map(Rc::new)); if quick.is_some() && self.icon_from.borrow().is_empty() { *self.icon.borrow_mut() = quick; self.notify() }
        let sharp = self.sharp_icon(&from).await; if host_of(&self.source()) != host_of(&url) { return }
        let (bytes, at) = match sharp { Some(Ok(x)) => x, Some(Err(())) => return, None if had.is_some() => return, None => (png, from) };
        let p = if self.private { favicons::decode(&bytes, favicons::screen()).map(Rc::new) } else { favicons::store(&url, &bytes) }; if p.is_some() { *self.icon_from.borrow_mut() = at; *self.icon.borrow_mut() = p; self.notify() }
    }
    /// The best icon the page offers and where it came from. `Err` if it's the one we're already showing.
    async fn sharp_icon(self: &Rc<Self>, from: &str) -> Option<std::result::Result<(Vec<u8>, String), ()>> {
        const LIST: &str = r#"[...document.querySelectorAll('link[rel~="icon" i]')].filter(l => l.href && l.href.length < 300000 && (!l.media || matchMedia(l.media).matches)).slice(0, 30).map(l => [l.href, /svg/i.test(l.type) || /\.svg([?#]|$)/i.test(l.href) ? 999 : Math.max(0, ...l.sizes.value.split(/\s+/).map(s => /^any$/i.test(s) ? 999 : parseInt(s) || 0))])"#;
        let mut l: Vec<_> = self.eval(LIST.into(), 3000).await.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default().iter().map(|x| favicons::Offer { url: x[0].as_str().unwrap_or("").into(), wide: x[1].as_u64().unwrap_or(0) as u32 }).collect();
        if !l.iter().any(|o| o.url == from) { l.push(favicons::Offer { url: from.into(), wide: 0 }) } favicons::rank(&mut l);
        let mut best: Option<(u32, Vec<u8>, String)> = None;
        for o in l.into_iter().take(4) {
            if *self.icon_from.borrow() == o.url { return Some(Err(())) }
            let Some(mut b) = self.fetch_icon(&o.url).await else { continue };
            let drawing = b.iter().find(|c| !c.is_ascii_whitespace()) == Some(&b'<') || b.starts_with(b"\xEF\xBB\xBF<"); if drawing || !favicons::is_png(&b) { let Some(p) = self.redraw_icon(&b, drawing).await else { continue }; b = p }
            let Some(w) = favicons::decode(&b, favicons::KEEP).map(|p| p.w) else { continue }; if best.as_ref().is_none_or(|x| w > x.0) { best = Some((w, b, o.url)) } if w >= 48 { break }
        }
        best.map(|b| Ok((b.1, b.2)))
    }
    /// Fetched by the engine, so it shares its cache and proxy, and without cookies.
    async fn fetch_icon(&self, url: &str) -> Option<Vec<u8>> {
        const MOST: usize = 1 << 20; if url.starts_with("data:") { return favicons::data_url(url) } if !omnibox::is_web_url(url) { return None }
        let tree = self.cdp("Page.getFrameTree", json!({})).await.ok()?; let r = self.cdp("Network.loadNetworkResource", json!({"frameId": tree["frameTree"]["frame"]["id"], "url": url, "options": {"disableCache": false, "includeCredentials": false}})).await.ok()?;
        let r = &r["resource"]; let s = r["stream"].as_str()?.to_string(); let mut out = vec![]; let mut whole = r["success"] == true && r["httpStatusCode"].as_f64() == Some(200.0);
        while whole { let Ok(p) = self.cdp("IO.read", json!({"handle": s, "size": 65536})).await else { whole = false; break }; let d = p["data"].as_str().unwrap_or(""); if p["base64Encoded"] == true { out.extend(favicons::unbase64(d.as_bytes()).unwrap_or_default()) } else { out.extend_from_slice(d.as_bytes()) } if p["eof"] == true { break } whole = out.len() < MOST }
        let _ = self.cdp("IO.close", json!({"handle": s})).await; (whole && !out.is_empty()).then_some(out)
    }
    /// Turns an icon of any kind into a PNG in the page's own locked-down process, so that a damaged or malicious file is never opened in this one. As a picture it can't run scripts or load anything, and the page can't see it.
    async fn redraw_icon(self: &Rc<Self>, b: &[u8], drawing: bool) -> Option<Vec<u8>> {
        let js = format!(r#"new Promise(r => {{ const i = new Image; i.onload = () => {{ const c = document.createElement("canvas"), M = {0}, a = i.width || M, b = i.height || M, S = {2} ? M : Math.min(M, Math.max(a, b)), k = S / Math.max(a, b); c.width = c.height = S; c.getContext("2d").drawImage(i, (S - a * k) / 2, (S - b * k) / 2, a * k, b * k); r(c.toDataURL("image/png")) }}; i.onerror = () => r(""); i.src = "data:{3};base64,{1}" }})"#, favicons::KEEP, favicons::base64(b), drawing, if drawing { "image/svg+xml" } else { "image/x-icon" });
        favicons::data_url(self.eval(js, 3000).await.ok()?.as_str()?).filter(|b| favicons::is_png(b))
    }

    fn on_new_window(&self, a: ICoreWebView2NewWindowRequestedEventArgs) {
        let _ = unsafe { a.SetHandled(true) }; let url = text(|p| unsafe { a.Uri(p) }); if is_ours(&url) { return }
        let Some(w) = self.window() else { return }; let me = self.rc();
        if !yes(|p| unsafe { a.IsUserInitiated(p) }) && settings::cur().block_popups {
            if !omnibox::is_web_url(&url) { return } // the engine stops sites from opening these themselves, so there's nothing to offer
            let from = host_of(&self.source()); let t = self.me.clone();
            let open = move || if let Some(t) = t.upgrade() && let Some(w) = t.window() { w.open_tab(Some(&url), true, Some(&t)); };
            return self.ask(Prompt { icon: "app-window", text: format!("Blocked a pop-up from {}", omnibox::short_host(&from)), stays: false, buttons: vec![("Open it", Rc::new(open), false)], dismissed: None })
        }
        let Ok(d) = (unsafe { a.GetDeferral() }) else { return }; let behind = crate::ui::input::open_in_background();
        spawn(async move {
            let t = w.open_tab(None, !behind, Some(&me)); t.opened_by_page.set(true);
            match t.ensure(false).await { Ok(Some(c)) => if let Err(e) = unsafe { a.SetNewWindow(&c) } { log(format!("New window: {e}")) }, Ok(None) => {}, Err(e) => log(format!("New window: {e}")) }
            let _ = unsafe { d.Complete() };
        });
    }

    fn on_download(&self, a: ICoreWebView2DownloadStartingEventArgs) {
        let _ = unsafe { a.SetHandled(true) }; let d = match unsafe { a.GetDeferral() } { Ok(d) => d, Err(e) => return log(format!("Download: {e}")) }; let me = self.rc(); // we show our own panel
        spawn(async move {
            let folder = downloads::folder(); let theirs = text(|p| unsafe { a.ResultFilePath(p) }); let mut path = downloads::path_for(&folder, &theirs); let mut ok = true;
            if settings::cur().ask_download {
                exec::sleep(1).await; // let the engine's callback return before opening a dialog
                let owner = me.window().map(|w| w.hwnd()); match dialogs::save_file(owner, &path, &[("All files", "*.*")]) { Some(p) => path = p, None => { ok = false; let _ = unsafe { a.SetCancel(true) }; } }
            }
            if ok && let Ok(op) = unsafe { a.SetResultFilePath(&h(&path.to_string_lossy())).and_then(|_| a.DownloadOperation()) } {
                me.downloads.set(me.downloads.get() + 1); let t = me.clone(); let over = Cell::new(false);
                let done = move || { if over.replace(true) { return } t.downloads.set(t.downloads.get() - 1); if let Some(w) = t.window() { w.download_finished(&t) } };
                match downloads::track(&op, me.private, done) { Ok(_) => if let Some(w) = me.window() { w.download_started(&me) }, Err(e) => { me.downloads.set(me.downloads.get() - 1); log(format!("Download: {e}")) } }
            } else if ok { log("Download: the engine didn't hand it over") }
            let _ = unsafe { d.Complete() };
        });
    }

    fn on_permission(&self, a: ICoreWebView2PermissionRequestedEventArgs) {
        let kind = get(|p| unsafe { a.PermissionKind(p) });
        let (what, icon) = match kind {
            COREWEBVIEW2_PERMISSION_KIND_CAMERA => ("use your camera", "camera"), COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => ("use your microphone", "mic"), COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => ("know your location", "map-pin"),
            COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => ("send notifications", "bell"), COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => ("read your clipboard", "clipboard"), COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => ("download several files", "download"),
            _ => return, // the engine's own prompt or default covers the rarer kinds
        };
        let Ok(d) = (unsafe { a.GetDeferral() }) else { return }; let a3 = a.cast::<ICoreWebView2PermissionRequestedEventArgs3>().ok(); if let Some(a) = &a3 { let _ = unsafe { a.SetSavesInProfile(!self.private) }; }
        let me = self.me.clone(); let host = host_of(&text(|p| unsafe { a.Uri(p) })); let done = Cell::new(false);
        // None is walking away without choosing: refused this time, asked again next time
        let answer = Rc::new(move |yes: Option<bool>| {
            if done.replace(true) { return }
            if yes == Some(true) && (kind == COREWEBVIEW2_PERMISSION_KIND_CAMERA || kind == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE) && let Some(t) = me.upgrade() { t.devices.set(true) }
            unsafe { if yes.is_none() && let Some(a) = &a3 { let _ = a.SetSavesInProfile(false); } let _ = a.SetState(if yes == Some(true) { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY }); let _ = d.Complete(); }
        });
        let (y, n, x) = (answer.clone(), answer.clone(), answer);
        self.ask(Prompt { icon, text: format!("{} wants to {what}", omnibox::short_host(&host)), stays: false, buttons: vec![("Allow", Rc::new(move || y(Some(true))), true), ("Block", Rc::new(move || n(Some(false))), false)], dismissed: Some(Rc::new(move || x(None))) });
    }

    pub fn ask(&self, p: Prompt) { self.prompts.borrow_mut().push(Rc::new(p)); self.soon(|t| t.notify()) }
    pub fn dismiss(&self, p: &Rc<Prompt>) {
        let had = { let mut l = self.prompts.borrow_mut(); let n = l.len(); l.retain(|x| !Rc::ptr_eq(x, p)); l.len() < n };
        if had { if let Some(f) = &p.dismissed { f() } self.soon(|t| t.notify()) }
    }

    fn on_failed(&self, a: &ICoreWebView2ProcessFailedEventArgs) {
        let kind = get(|p| unsafe { a.ProcessFailedKind(p) }); let more = a.cast::<ICoreWebView2ProcessFailedEventArgs2>().ok();
        let what = match kind { COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => "BrowserProcessExited".into(), COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => "RenderProcessExited".into(), COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => "RenderProcessUnresponsive".into(), k => format!("kind {}", k.0) };
        let why = match more.as_ref().map(|m| get(|p| unsafe { m.Reason(p) })) { Some(COREWEBVIEW2_PROCESS_FAILED_REASON_CRASHED) => "Crashed".into(), Some(COREWEBVIEW2_PROCESS_FAILED_REASON_OUT_OF_MEMORY) => "OutOfMemory".into(), r => format!("reason {}", r.map_or(-1, |r| r.0)) };
        log(format!("Process failed: {what} {why} {:#X}", more.as_ref().map_or(0, |m| get(|p| unsafe { m.ExitCode(p) }))));
        match kind {
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => post(env::mark_lost),
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => self.soon(|t| if t.awake() {
                t.last_scroll.set(0.0); t.release(State::Crashed); if !t.is_internal() || t.revived.replace(Some(Instant::now())).is_some_and(|w| w.elapsed().as_secs() < 60) { return }
                // our own pages have nothing to lose, so they come straight back, once a minute at most
                t.state.set(State::Suspended); if t.is_shown() { let t = t.clone(); spawn(async move { if let Err(e) = t.ensure(true).await && let Some(w) = t.window() { w.engine_failed(e) } }) }
            }),
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE if !self.prompts.borrow().iter().any(|p| p.icon == "clock") => {
                let (a, b) = (self.me.clone(), self.me.clone());
                self.ask(Prompt { icon: "clock", text: "This page has stopped responding".into(), stays: false, dismissed: None, buttons: vec![("Reload", Rc::new(move || if let Some(t) = a.upgrade() { t.reload(false) }), true), ("Close tab", Rc::new(move || if let Some(t) = b.upgrade() && let Some(w) = t.window() { w.close_tab(&t, false) }), false)] })
            }
            _ => {}
        }
    }
}

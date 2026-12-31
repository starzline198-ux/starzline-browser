//! Adjusts the right-click menu on web pages: tabs instead of windows, your search engine.
use super::com::{get, h, text, yes};
use super::{env, tab::Tab};
use crate::core::{omnibox, settings};
use crate::{app, exec};
use std::rc::Rc;
use webview2_com::CustomItemSelectedEventHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::{Interface, Result};

pub fn customise(t: &Rc<Tab>, a: &ICoreWebView2ContextMenuRequestedEventArgs) -> Result<()> { unsafe {
    let Some(env) = env::current() else { return Ok(()) }; let env: ICoreWebView2Environment9 = env.cast()?; let items = a.MenuItems()?; let at = a.ContextMenuTarget()?; let mut add = vec![];
    let make = |label: String, run: Box<dyn Fn(&Rc<Tab>)>| -> Result<ICoreWebView2ContextMenuItem> {
        let i = env.CreateContextMenuItem(&h(&label.replace('&', "&&")), None, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND)?; let run: Rc<dyn Fn(&Rc<Tab>)> = run.into(); let t = Rc::downgrade(t); let mut tk = 0;
        i.add_CustomItemSelected(&CustomItemSelectedEventHandler::create(Box::new(move |_, _| { let (t, run) = (t.clone(), run.clone()); exec::post(move || if let Some(t) = t.upgrade() { run(&t) }); Ok(()) })), &mut tk)?; Ok(i)
    };
    for n in (0..get(|p| items.Count(p))).rev() { let i = items.GetValueAtIndex(n)?; if ["openLinkInNewWindow", "share", "webCapture", "webSelect"].contains(&text(|p| i.Name(p)).as_str()) { items.RemoveValueAtIndex(n)? } }
    let link = if yes(|p| at.HasLinkUri(p)) { text(|p| at.LinkUri(p)) } else { String::new() };
    if omnibox::is_web_url(&link) { let l = link.clone(); add.push(make("Open link in new tab".into(), Box::new(move |t| if let Some(w) = t.window() { w.open_tab(Some(&l), false, Some(t)); }))?); { let l = link.clone(); add.push(make("Open link in split view".into(), Box::new(move |t| if let Some(w) = t.window() && t.is_active() { let n = w.open_tab(Some(&l), false, Some(t)); w.split(t, &n) }))?) } if !t.private { { let l = link.clone(); add.push(make("Open link in private window".into(), Box::new(move |_| { app::open_window(true, Some(&l)); }))?) } } add.push(make("Send link to your phone".into(), Box::new(move |t| if let Some(w) = t.window() { w.show_phone(&link) }))?) }
    let words = if yes(|p| at.HasSelection(p)) { text(|p| at.SelectionText(p)).trim().to_string() } else { String::new() };
    if !words.is_empty() {
        let shown = if words.chars().count() > 28 { format!("{}…", words.chars().take(28).collect::<String>().trim_end()) } else { words.clone() }.replace('\r', "").replace('\n', " "); let w1 = words.clone();
        add.push(make(format!("Search {} for “{shown}”", settings::engine_name()), Box::new(move |t| if let Some(w) = t.window() { w.open_tab(Some(&settings::search_url(&w1)), true, Some(t)); }))?);
    }
    if add.is_empty() && !yes(|p| at.IsEditable(p)) && omnibox::is_web_url(&t.address()) { add.push(make("Send page to your phone".into(), Box::new(|t| if let Some(w) = t.window() { w.show_phone(&t.address()) }))?) }
    if !add.is_empty() { add.push(env.CreateContextMenuItem(&h(""), None, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR)?); for (n, i) in add.iter().enumerate() { items.InsertValueAtIndex(n as u32, i)? } } Ok(())
} }

//! Tells screen readers, and our own tests, what's on screen. Everything comes from the list a surface made while drawing.
#![allow(non_upper_case_globals)] // the names Windows gives these constants
use super::surface::{El, Role, Surface};
use crate::exec::post;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::*;
use windows::core::{BOOL, BSTR, Interface, PCWSTR, IUnknown, Result, implement};

thread_local! { static ROOTS: RefCell<HashMap<isize, IRawElementProviderSimple>> = RefCell::new(HashMap::new()); }

/// The whole surface when `id` is None, otherwise one thing on it. It's looked up by name every time, because drawing makes a new list.
#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot, IInvokeProvider, ISelectionItemProvider, IValueProvider, IExpandCollapseProvider)]
struct Node { s: Weak<Surface>, id: Option<String> }
fn gone_error() -> windows::core::Error { windows::core::Error::from_hresult(windows::core::HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32)) }

impl Node {
    fn surface(&self) -> Result<Rc<Surface>> { self.s.upgrade().filter(|s| s.alive()).ok_or_else(gone_error) }
    fn el(&self) -> Result<El> { let s = self.surface()?; let id = self.id.as_ref().ok_or_else(gone_error)?; s.el(id).ok_or_else(gone_error) }
    fn make<T: Interface>(&self, id: Option<String>) -> Result<T> { let u: IUnknown = Node { s: self.s.clone(), id }.into(); u.cast() }
}
fn number(s: &str) -> i32 { s.bytes().fold(0x811C9DC5u32, |h, b| (h ^ b as u32).wrapping_mul(0x01000193)) as i32 }

impl IRawElementProviderSimple_Impl for Node_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> { Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading) }
    fn GetPatternProvider(&self, p: UIA_PATTERN_ID) -> Result<IUnknown> {
        let e = self.el()?; let ok = match p { UIA_InvokePatternId => e.click.is_some() && !e.opens && e.role != Role::Tab, UIA_ExpandCollapsePatternId => e.opens, UIA_SelectionItemPatternId => e.role == Role::Tab, UIA_ValuePatternId => e.role == Role::Edit, _ => false };
        if ok { self.make(self.id.clone()) } else { Err(windows::core::Error::empty()) }
    }
    fn GetPropertyValue(&self, p: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let s = self.surface()?; let text = |t: &str| Ok(VARIANT::from(BSTR::from(t))); let yes = |b: bool| Ok(VARIANT::from(b)); let none = || Ok(VARIANT::default());
        if p == UIA_FrameworkIdPropertyId { return text("Starzline") }
        let Some(_) = &self.id else { return none() }; let e = self.el()?;
        match p {
            UIA_NamePropertyId => text(&e.name), UIA_AutomationIdPropertyId => text(e.auto), UIA_ItemStatusPropertyId => text(e.status), UIA_HelpTextPropertyId => text(&e.help),
            UIA_ClassNamePropertyId => text(if e.role == Role::Tab { "StarzlineTab" } else { "" }),
            UIA_ControlTypePropertyId => Ok(VARIANT::from(match e.role { Role::Button => UIA_ButtonControlTypeId, Role::Tab => UIA_TabItemControlTypeId, Role::Tabs => UIA_TabControlTypeId, Role::Text => UIA_TextControlTypeId, Role::Edit => UIA_EditControlTypeId, Role::Item => UIA_MenuItemControlTypeId, Role::Tip => UIA_ToolTipControlTypeId }.0)),
            UIA_IsEnabledPropertyId => yes(!e.off), UIA_IsKeyboardFocusablePropertyId => yes(e.focusable && !e.off), UIA_HasKeyboardFocusPropertyId => yes(s.focused().as_deref() == Some(&e.id) && has_keyboard(&s, &e)),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => yes(true), UIA_IsOffscreenPropertyId => yes(false), UIA_IsPasswordPropertyId => yes(false),
            _ => none(),
        }
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> { if self.id.is_some() { return Err(windows::core::Error::empty()) } unsafe { UiaHostProviderFromHwnd(self.surface()?.hwnd()) } }
}
fn has_keyboard(s: &Surface, e: &El) -> bool { match &e.edit { Some(b) => b.focused(), None => unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() == s.hwnd() } } }

impl IRawElementProviderFragment_Impl for Node_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let s = self.surface()?; let els = s.els(); let none = || Err(windows::core::Error::empty()); let one = |e: Option<&El>| match e { Some(e) => self.make(Some(e.id.clone())), None => none() };
        match &self.id {
            None => match d { NavigateDirection_FirstChild => one(els.first()), NavigateDirection_LastChild => one(els.last()), _ => none() },
            Some(id) => { let i = els.iter().position(|e| e.id == *id); match d { NavigateDirection_Parent => self.make(None), NavigateDirection_NextSibling => one(i.and_then(|i| els.get(i + 1))), NavigateDirection_PreviousSibling => one(i.and_then(|i| i.checked_sub(1)).and_then(|i| els.get(i))), _ => none() } }
        }
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        let Some(id) = &self.id else { return Ok(std::ptr::null_mut()) }; let s = self.surface()?;
        unsafe { let a = SafeArrayCreateVector(VT_I4, 0, 3); for (i, v) in [UiaAppendRuntimeId as i32, s.hwnd().0 as isize as i32, number(id)].into_iter().enumerate() { SafeArrayPutElement(a, &(i as i32), (&raw const v).cast())? } Ok(a) }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> { let s = self.surface()?; if self.id.is_none() { return Ok(UiaRect::default()) } let r = s.to_screen(self.el()?.rect); Ok(UiaRect { left: r.left as f64, top: r.top as f64, width: (r.right - r.left) as f64, height: (r.bottom - r.top) as f64 }) }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> { Ok(std::ptr::null_mut()) }
    fn SetFocus(&self) -> Result<()> { let s = self.surface()?; if let Some(id) = &self.id { s.set_focus(Some(id.clone()), true) } Ok(()) }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> { self.make(None) }
}
impl IRawElementProviderFragmentRoot_Impl for Node_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> { let s = self.surface()?; let e = s.els().into_iter().rev().find(|e| { let r = s.to_screen(e.rect); x >= r.left as f64 && x < r.right as f64 && y >= r.top as f64 && y < r.bottom as f64 }); self.make(e.map(|e| e.id)) }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> { let s = self.surface()?; match s.focused().and_then(|f| s.el(&f)) { Some(e) if has_keyboard(&s, &e) => self.make(Some(e.id)), _ => Err(windows::core::Error::empty()) } }
}
impl IInvokeProvider_Impl for Node_Impl { fn Invoke(&self) -> Result<()> { let e = self.el()?; if e.off { return Err(windows::core::Error::from_hresult(windows::core::HRESULT(UIA_E_ELEMENTNOTENABLED as i32))) } if let Some(f) = e.click { post(move || f()) } Ok(()) } }
impl IExpandCollapseProvider_Impl for Node_Impl {
    fn Expand(&self) -> Result<()> { if let Some(f) = self.el()?.click { post(move || f()) } Ok(()) }
    fn Collapse(&self) -> Result<()> { Ok(()) }
    fn ExpandCollapseState(&self) -> Result<ExpandCollapseState> { Ok(ExpandCollapseState_Collapsed) }
}
impl ISelectionItemProvider_Impl for Node_Impl {
    fn Select(&self) -> Result<()> { if let Some(f) = self.el()?.click { post(move || f()) } Ok(()) }
    fn AddToSelection(&self) -> Result<()> { self.Select() }
    fn RemoveFromSelection(&self) -> Result<()> { Ok(()) }
    fn IsSelected(&self) -> Result<BOOL> { Ok(self.el()?.selected.into()) }
    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> { Err(windows::core::Error::empty()) }
}
impl IValueProvider_Impl for Node_Impl {
    fn SetValue(&self, v: &PCWSTR) -> Result<()> { let e = self.el()?; let s = unsafe { v.to_string() }.unwrap_or_default(); if let Some(b) = e.edit { post(move || b.enter(&s)) } Ok(()) }
    fn Value(&self) -> Result<BSTR> { let e = self.el()?; Ok(match &e.edit { Some(b) if b.focused() || e.value.is_empty() => b.text(), _ => e.value.clone() }.into()) }
    fn IsReadOnly(&self) -> Result<BOOL> { Ok(false.into()) }
}

fn root(s: &Surface) -> IRawElementProviderSimple { let h = s.hwnd().0 as isize; ROOTS.with(|r| r.borrow_mut().entry(h).or_insert_with(|| Node { s: s.me.clone(), id: None }.into()).clone()) }
/// Windows asks each window for its description with a message.
pub fn answer(s: &Rc<Surface>, w: WPARAM, l: LPARAM) -> Option<LRESULT> { (l.0 as i32 == UiaRootObjectId).then(|| unsafe { UiaReturnRawElementProvider(s.hwnd(), w, l, &root(s)) }) }
pub fn gone(h: HWND) { if let Some(p) = ROOTS.with(|r| r.borrow_mut().remove(&(h.0 as isize))) { unsafe { let _ = UiaReturnRawElementProvider(h, WPARAM(0), LPARAM(0), None); let _ = UiaDisconnectProvider(&p); } } }
fn listening() -> bool { unsafe { UiaClientsAreListening().as_bool() } }
pub fn structure_changed(s: &Surface) { if !listening() || ROOTS.with(|r| !r.borrow().contains_key(&(s.hwnd().0 as isize))) { return } let p = root(s); post(move || { let _ = unsafe { UiaRaiseStructureChangedEvent(&p, StructureChangeType_ChildrenInvalidated, std::ptr::null_mut(), 0) }; }) }
pub fn focus_changed(s: &Surface, id: &str) { if !listening() { return } let n: IRawElementProviderSimple = Node { s: s.me.clone(), id: Some(id.into()) }.into(); post(move || { let _ = unsafe { UiaRaiseAutomationEvent(&n, UIA_AutomationFocusChangedEventId) }; }) }
/// Reads a passing message aloud.
pub fn announce(s: &Surface, text: &str) { if !listening() { return } let (p, t) = (root(s), BSTR::from(text)); post(move || { let _ = unsafe { UiaRaiseNotificationEvent(&p, NotificationKind_ActionCompleted, NotificationProcessing_ImportantMostRecent, &t, &BSTR::from("starzline")) }; }) }

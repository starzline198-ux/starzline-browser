//! Photos, links, text and files dragged over the window from a page or another program. The pages take drops themselves;
//! the window only turns to a tab that something is held over, so that it can be dropped on that tab's page.
use super::window::Window;
use crate::{core::paths::log, exec};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use windows::Win32::Foundation::{HWND, POINT, POINTL};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IDataObject};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{CLSID_DragDropHelper, IDropTargetHelper};
use windows::core::{Ref, Result, implement};

/// How long something has to be held over a tab. Passing over the row on the way somewhere else shouldn't open every tab.
const HOLD: u32 = 350;
/// What it's held over, and which hold this is: an older one's timer finds that it no longer counts.
#[derive(Default)]
struct Held { over: RefCell<Option<String>>, turn: Cell<u32> }

#[implement(IDropTarget)]
struct Target { w: Weak<Window>, h: HWND, held: Rc<Held>, ghost: Option<IDropTargetHelper> }
pub fn accept(w: Weak<Window>, h: HWND) { let ghost = unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) }.ok(); let t: IDropTarget = Target { w, h, held: Rc::default(), ghost }.into(); if let Err(e) = unsafe { RegisterDragDrop(h, &t) } { log(format!("Dropping: {e}")) } }
pub fn refuse(h: HWND) { let _ = unsafe { RevokeDragDrop(h) }; }

impl Target {
    /// Says whether it's over a tab, and starts the wait when it has just got there.
    fn over(&self, at: &POINTL) -> bool {
        let Some(w) = self.w.upgrade() else { return false }; let mut p = POINT { x: at.x, y: at.y }; let _ = unsafe { ScreenToClient(self.h, &mut p) }; let s = w.surface(); let k = s.scale(); let (x, y) = (p.x as f32 / k, p.y as f32 / k); w.strip.nudge(x, y, &w);
        let id = s.hit(x, y).map(|e| e.id).filter(|id| w.strip.opens(&w, id)); let there = id.is_some(); if *self.held.over.borrow() == id { return there }
        let turn = self.held.turn.get().wrapping_add(1); self.held.turn.set(turn); *self.held.over.borrow_mut() = id.clone(); s.set_hot(id.clone());
        // not from inside the call, which the program it's dragged from is waiting for
        if let Some(id) = id { let (w, held) = (self.w.clone(), self.held.clone()); exec::after(HOLD, move || if held.turn.get() == turn && let Some(w) = w.upgrade() { w.strip.open(&w, &id) }); } there
    }
    fn left(&self) { self.held.turn.set(self.held.turn.get().wrapping_add(1)); if self.held.over.take().is_some() && let Some(w) = self.w.upgrade() { w.surface().set_hot(None) } }
}
/// The pointer to show over a tab. The "not allowed" one would say that holding it there is no use.
fn shown(there: bool, may: DROPEFFECT) -> DROPEFFECT { if !there { return DROPEFFECT_NONE } [DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE].into_iter().find(|e| may.0 & e.0 != 0).unwrap_or(DROPEFFECT_NONE) }
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, at: &POINTL, e: *mut DROPEFFECT) -> Result<()> { unsafe { *e = shown(self.over(at), *e); if let (Some(g), Some(d)) = (&self.ghost, d.as_ref()) { let _ = g.DragEnter(self.h, d, &POINT { x: at.x, y: at.y }, *e); } Ok(()) } }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, at: &POINTL, e: *mut DROPEFFECT) -> Result<()> { unsafe { *e = shown(self.over(at), *e); if let Some(g) = &self.ghost { let _ = g.DragOver(&POINT { x: at.x, y: at.y }, *e); } Ok(()) } }
    fn DragLeave(&self) -> Result<()> { self.left(); if let Some(g) = &self.ghost { let _ = unsafe { g.DragLeave() }; } Ok(()) }
    // let go on the tab itself: turn to it, but nothing was taken, so the program it came from mustn't think it was
    fn Drop(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, at: &POINTL, e: *mut DROPEFFECT) -> Result<()> { unsafe {
        self.over(at); let id = self.held.over.borrow().clone(); self.left(); *e = DROPEFFECT_NONE; if let (Some(g), Some(d)) = (&self.ghost, d.as_ref()) { let _ = g.Drop(d, &POINT { x: at.x, y: at.y }, DROPEFFECT_NONE); }
        if let Some(id) = id { let w = self.w.clone(); exec::post(move || if let Some(w) = w.upgrade() { w.strip.open(&w, &id) }) } Ok(())
    } }
}

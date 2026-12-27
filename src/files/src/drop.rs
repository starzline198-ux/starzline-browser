//! Dragging files in and out.
use crate::core::paths::log;
use crate::list::{inside, same};
use crate::ui::window::Window;
use crate::{clip, exec, ops};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Weak;
use windows::Win32::Foundation::{HWND, POINT, POINTL};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IDataObject};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::{MK_CONTROL, MK_SHIFT, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::{CLSID_DragDropHelper, IDropTargetHelper, SHDoDragDrop};
use windows::core::{Ref, Result, implement};

/// Lets the person drag these out. Returns when they let go. Whoever they land on does the copying or moving, so nothing is removed here.
pub fn drag(h: HWND, l: &[PathBuf]) { if ops::testing() { return log(format!("drag {l:?}")) } match clip::data(l) { Ok(d) => if let Err(e) = unsafe { SHDoDragDrop(Some(h), &d, None, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK) } { log(format!("Dragging: {e}")) }, Err(e) => log(format!("Dragging: {e}")) } }

/// Whether these would be copied or moved there, or None when it makes no sense. Within one drive files move, as in File Explorer; Ctrl copies and Shift moves.
pub fn effect(l: &[PathBuf], to: &Path, ctrl: bool, shift: bool) -> Option<bool> {
    if l.is_empty() || l.iter().any(|p| same(p, to) || inside(to, p)) { return None } let root = |p: &Path| p.ancestors().last().map(Path::to_path_buf).unwrap_or_default(); let moves = if ctrl { false } else { shift || l.iter().all(|p| same(&root(p), &root(to))) };
    if moves && l.iter().all(|p| p.parent().is_some_and(|d| same(d, to))) { None } else { Some(moves) }
}

#[implement(IDropTarget)]
struct Target { w: Weak<Window>, h: HWND, held: RefCell<Vec<PathBuf>>, ghost: Option<IDropTargetHelper> }
/// Accepts files dropped on this window.
pub fn accept(w: Weak<Window>, h: HWND) { let ghost = unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) }.ok(); let t: IDropTarget = Target { w, h, held: RefCell::default(), ghost }.into(); if let Err(e) = unsafe { RegisterDragDrop(h, &t) } { log(format!("Dropping: {e}")) } }
pub fn refuse(h: HWND) { let _ = unsafe { RevokeDragDrop(h) }; }

impl Target {
    /// Where it would go from here and how, lit up in the window.
    fn plan(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, may: DROPEFFECT) -> Option<(PathBuf, bool)> {
        let w = self.w.upgrade()?; let l = self.held.borrow(); let to = if l.is_empty() { None } else { w.drop_place(at.x, at.y) }; let r = to.and_then(|to| effect(&l, &to, keys.0 & MK_CONTROL.0 != 0, keys.0 & MK_SHIFT.0 != 0).map(|m| (to, m && may.0 & DROPEFFECT_MOVE.0 != 0))).filter(|r| r.1 || may.0 & DROPEFFECT_COPY.0 != 0); if r.is_none() { w.drop_nowhere() } r
    }
}
fn shown(p: &Option<(PathBuf, bool)>) -> DROPEFFECT { match p { Some((_, true)) => DROPEFFECT_MOVE, Some(_) => DROPEFFECT_COPY, None => DROPEFFECT_NONE } }
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, e: *mut DROPEFFECT) -> Result<()> { unsafe { let Some(d) = d.as_ref() else { *e = DROPEFFECT_NONE; return Ok(()) }; *self.held.borrow_mut() = clip::files(d); *e = shown(&self.plan(keys, at, *e)); if let Some(g) = &self.ghost { let _ = g.DragEnter(self.h, d, &POINT { x: at.x, y: at.y }, *e); } Ok(()) } }
    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, e: *mut DROPEFFECT) -> Result<()> { unsafe { *e = shown(&self.plan(keys, at, *e)); if let Some(g) = &self.ghost { let _ = g.DragOver(&POINT { x: at.x, y: at.y }, *e); } Ok(()) } }
    fn DragLeave(&self) -> Result<()> { self.held.borrow_mut().clear(); if let Some(w) = self.w.upgrade() { w.drop_nowhere() } if let Some(g) = &self.ghost { let _ = unsafe { g.DragLeave() }; } Ok(()) }
    fn Drop(&self, d: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, e: *mut DROPEFFECT) -> Result<()> { unsafe {
        let p = self.plan(keys, at, *e); if let (Some(g), Some(d)) = (&self.ghost, d.as_ref()) { let _ = g.Drop(d, &POINT { x: at.x, y: at.y }, shown(&p)); } let l = std::mem::take(&mut *self.held.borrow_mut()); if let Some(w) = self.w.upgrade() { w.drop_nowhere() }
        // we do the moving ourselves, so the program it came from is told there's nothing for it to remove
        *e = match &p { Some((_, false)) => DROPEFFECT_COPY, _ => DROPEFFECT_NONE }; if let (Some((to, moves)), Some(w)) = (p, self.w.upgrade()) { exec::post(move || w.act(if moves { ops::Job::Move { what: l, to } } else { ops::Job::Copy { what: l, to } })) } Ok(())
    } }
}

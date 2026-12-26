//! A JSON file that saves itself shortly after the last change, and never leaves a half-written file behind.
use super::paths::log;
use crate::exec::{self, Timer};
use serde::{Serialize, de::DeserializeOwned};
use std::cell::{Cell, Ref, RefCell, RefMut};
use std::path::{Path, PathBuf};
use windows::Win32::Storage::FileSystem::{REPLACE_FILE_FLAGS, ReplaceFileW};
use windows::core::HSTRING;

pub struct JsonFile<T: 'static> { path: PathBuf, delay: u32, value: RefCell<T>, timer: Cell<Option<Timer>>, before: RefCell<Option<Box<dyn Fn(&mut T)>>> }

impl<T: Serialize + DeserializeOwned + Default + 'static> JsonFile<T> {
    /// There are only a handful of these and they live as long as the program.
    pub fn open(path: PathBuf, delay: u32) -> &'static Self {
        let value = read(&path).or_else(|| read(&suffixed(&path, ".bak"))).unwrap_or_default();
        Box::leak(Box::new(Self { path, delay, value: RefCell::new(value), timer: Cell::new(None), before: RefCell::new(None) }))
    }
    pub fn get(&self) -> Ref<'_, T> { self.value.borrow() }
    pub fn edit(&self) -> RefMut<'_, T> { self.value.borrow_mut() }
    /// Runs just before each write, to bring the value up to date.
    pub fn before_save(&self, f: impl Fn(&mut T) + 'static) { *self.before.borrow_mut() = Some(Box::new(f)); }
    pub fn stop_asking(&self) { *self.before.borrow_mut() = None; }
    pub fn changed(&'static self) { if self.timer.get().is_none() { self.timer.set(Some(exec::after(self.delay, || self.flush()))); } }
    pub fn flush(&self) {
        if let Some(t) = self.timer.take() { t.cancel() }
        if let Some(f) = &*self.before.borrow() { f(&mut self.value.borrow_mut()) }
        if let Err(e) = self.write() { log(format!("Saving {}: {e}", self.path.display())) }
    }
    fn write(&self) -> Result<(), String> {
        let tmp = suffixed(&self.path, ".tmp");
        std::fs::write(&tmp, serde_json::to_vec(&*self.value.borrow()).map_err(super::say)?).map_err(super::say)?;
        if !self.path.exists() { return std::fs::rename(&tmp, &self.path).map_err(super::say) }
        let (to, from, bak) = (HSTRING::from(self.path.as_os_str()), HSTRING::from(tmp.as_os_str()), HSTRING::from(suffixed(&self.path, ".bak").as_os_str()));
        unsafe { ReplaceFileW(&to, &from, &bak, REPLACE_FILE_FLAGS(0), None, None) }.map_err(super::say)
    }
}

fn suffixed(p: &Path, s: &str) -> PathBuf { let mut o = p.as_os_str().to_owned(); o.push(s); o.into() }
fn read<T: DeserializeOwned>(p: &Path) -> Option<T> {
    let b = std::fs::read(p).ok()?;
    let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b);
    serde_json::from_slice(b).map_err(|e| log(format!("Reading {}: {e}", p.display()))).ok()
}

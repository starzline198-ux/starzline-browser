//! Reads real memory figures from Windows. "Private working set" is the number Task Manager shows:
//! physical RAM only that process is using.
use std::collections::{HashMap, HashSet, VecDeque};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

#[derive(Clone, Copy, Default, Debug)]
pub struct Proc { pub pid: u32, pub parent: u32, pub created: i64, pub private: i64, pub working: i64, pub commit: i64, pub cpu: i64 }

#[link(name = "ntdll", kind = "raw-dylib")]
unsafe extern "system" { fn NtQuerySystemInformation(class: i32, buf: *mut u8, len: u32, needed: *mut u32) -> i32; }

pub fn all() -> HashMap<u32, Proc> {
    let mut size = 512 * 1024usize;
    for _ in 0..6 {
        let mut buf = vec![0u64; size / 8]; let mut needed = 0; // u64 keeps it aligned
        if unsafe { NtQuerySystemInformation(5, buf.as_mut_ptr().cast(), size as u32, &mut needed) } != 0 { size = size.max(needed as usize) + 128 * 1024; continue }
        // offsets are for SYSTEM_PROCESS_INFORMATION on 64-bit Windows
        let bytes: &[u8] = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast(), buf.len() * 8) };
        let mut map = HashMap::new(); let mut p = 0;
        loop {
            let Some(e) = bytes.get(p..p + 208) else { break }; let n = |o: usize| i64::from_le_bytes(e[o..o + 8].try_into().unwrap());
            let i = Proc { private: n(8), created: n(32), cpu: n(40) + n(48), pid: n(80) as u32, parent: n(88) as u32, working: n(144), commit: n(200) }; map.insert(i.pid, i);
            let next = u32::from_le_bytes(e[..4].try_into().unwrap()) as usize; if next == 0 { break } p += next;
        }
        return map;
    }
    HashMap::new()
}
/// Processes and everything they started, directly or not.
pub fn tree(all: &HashMap<u32, Proc>, roots: &[u32]) -> Vec<Proc> {
    let mut seen = HashSet::new(); let mut out = vec![]; let mut queue: VecDeque<u32> = roots.iter().copied().collect();
    while let Some(id) = queue.pop_front() {
        let Some(me) = all.get(&id) else { continue }; if !seen.insert(id) { continue } out.push(*me);
        queue.extend(all.values().filter(|c| c.parent == id && c.created >= me.created).map(|c| c.pid)); // a parent id can be reused
    }
    out
}
/// Total and available RAM in bytes.
pub fn system() -> (i64, i64) {
    let mut s = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let _ = unsafe { GlobalMemoryStatusEx(&mut s) }; (s.ullTotalPhys as i64, s.ullAvailPhys as i64)
}

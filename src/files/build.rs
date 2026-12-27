//! Puts the icon, version and manifest into the program.
use std::env::var;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn pad(v: &mut Vec<u8>) { while v.len() % 4 != 0 { v.push(0) } }
fn u16s(v: &mut Vec<u8>, l: &[u16]) { for x in l { v.extend(x.to_le_bytes()) } }
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }
/// One entry of a Windows .res file.
fn entry(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) { out.extend((data.len() as u32).to_le_bytes()); out.extend(32u32.to_le_bytes()); u16s(out, &[0xFFFF, kind, 0xFFFF, id]); out.extend([0; 4]); u16s(out, &[0x1030, 1033]); out.extend([0; 8]); out.extend(data); pad(out) }
/// A block of version information: a name, a value, and more blocks inside.
fn block(name: &str, value: &[u8], words: bool, inside: &[Vec<u8>]) -> Vec<u8> {
    let mut v = vec![]; u16s(&mut v, &[0, if words { value.len() / 2 } else { value.len() } as u16, words as u16]); u16s(&mut v, &wide(name)); pad(&mut v); v.extend(value); for i in inside { pad(&mut v); v.extend(i) } let n = v.len() as u16; v[..2].copy_from_slice(&n.to_le_bytes()); v
}
fn text(name: &str, value: &str) -> Vec<u8> { let mut b = vec![]; u16s(&mut b, &wide(value)); block(name, &b, true, &[]) }

fn main() {
    let root = PathBuf::from(var("CARGO_MANIFEST_DIR").unwrap()); let out = PathBuf::from(var("OUT_DIR").unwrap()); let version = var("CARGO_PKG_VERSION").unwrap();
    for f in ["files.ico", "app.manifest", "build.rs"] { println!("cargo:rerun-if-changed={f}") }
    let mut res = vec![0, 0, 0, 0, 32, 0, 0, 0, 0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0]; res.extend([0; 16]);
    let ico = fs::read(root.join("files.ico")).unwrap(); let n = u16::from_le_bytes([ico[4], ico[5]]) as usize; let mut group = ico[..6].to_vec();
    for i in 0..n { let e = &ico[6 + i * 16..22 + i * 16]; let at = |o: usize| u32::from_le_bytes(e[o..o + 4].try_into().unwrap()) as usize; let id = i as u16 + 1; entry(&mut res, 3, id, &ico[at(12)..at(12) + at(8)]); group.extend(&e[..12]); group.extend(id.to_le_bytes()) } entry(&mut res, 14, 1, &group);
    let v: Vec<u32> = version.split('.').map(|x| x.parse().unwrap()).chain(Some(0)).collect(); let mut fixed = vec![]; for x in [0xFEEF04BD, 0x10000, v[0] << 16 | v[1], v[2] << 16 | v[3], v[0] << 16 | v[1], v[2] << 16 | v[3], 0x3F, 0, 0x40004, 1, 0, 0, 0] { fixed.extend(x.to_le_bytes()) }
    let strings: Vec<_> = [("CompanyName", "Starzline"), ("FileDescription", "Starzline Files"), ("FileVersion", &*version), ("InternalName", "StarzlineFiles"), ("LegalCopyright", "Copyright (c) 2026 Starzline"), ("OriginalFilename", "StarzlineFiles.exe"), ("ProductName", "Starzline Files"), ("ProductVersion", &*version)].iter().map(|s| text(s.0, s.1)).collect();
    let mut lang = vec![]; u16s(&mut lang, &[0x409, 1200]); entry(&mut res, 16, 1, &block("VS_VERSION_INFO", &fixed, false, &[block("StringFileInfo", &[], true, &[block("040904B0", &[], true, &strings)]), block("VarFileInfo", &[], true, &[block("Translation", &lang, false, &[])])]));
    entry(&mut res, 24, 1, &fs::read(root.join("app.manifest")).unwrap()); let (r, o) = (out.join("app.res"), out.join("app.o")); fs::write(&r, res).unwrap();
    let ok = Command::new(root.join("../../.tools/binutils/windres.exe")).args(["-J", "res", "-O", "coff", "-F", "pe-x86-64"]).arg(&r).arg(&o).status().expect("windres is missing: run tools/setup.ps1"); assert!(ok.success(), "windres failed"); println!("cargo:rustc-link-arg-bins={}", o.display());
}

//! Packs the built-in pages, icons, version and manifest into the program, and puts the two files it needs beside it.
use std::env::var;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn pad(v: &mut Vec<u8>) { while v.len() % 4 != 0 { v.push(0) } }
fn u16s(v: &mut Vec<u8>, l: &[u16]) { for x in l { v.extend(x.to_le_bytes()) } }
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }
/// One entry of a Windows .res file.
fn entry(out: &mut Vec<u8>, kind: u16, id: u16, lang: u16, data: &[u8]) { out.extend((data.len() as u32).to_le_bytes()); out.extend(32u32.to_le_bytes()); u16s(out, &[0xFFFF, kind, 0xFFFF, id]); out.extend([0; 4]); u16s(out, &[0x1030, lang]); out.extend([0; 8]); out.extend(data); pad(out) }
/// A block of version information: a name, a value, and more blocks inside.
fn block(name: &str, value: &[u8], words: bool, inside: &[Vec<u8>]) -> Vec<u8> {
    let mut v = vec![]; u16s(&mut v, &[0, if words { value.len() / 2 } else { value.len() } as u16, words as u16]); u16s(&mut v, &wide(name)); pad(&mut v); v.extend(value); for i in inside { pad(&mut v); v.extend(i) } let n = v.len() as u16; v[..2].copy_from_slice(&n.to_le_bytes()); v
}
fn text(name: &str, value: &str) -> Vec<u8> { let mut b = vec![]; u16s(&mut b, &wide(value)); block(name, &b, true, &[]) }

fn main() {
    let root = PathBuf::from(var("CARGO_MANIFEST_DIR").unwrap()); let repo = root.join("../..").canonicalize().unwrap(); let repo = PathBuf::from(repo.to_string_lossy().trim_start_matches(r"\\?\")); let out = PathBuf::from(var("OUT_DIR").unwrap()); let assets = repo.join("src/Starzline/Assets"); let version = var("CARGO_PKG_VERSION").unwrap();
    // the pages, exactly the files the program will ever hand out
    let mut files = vec![("/logo.png".to_string(), assets.join("logo.png")), ("/figtree-400.ttf".into(), repo.join("src/web/static/fonts/figtree-400.ttf")), ("/figtree-600.ttf".into(), repo.join("src/web/static/fonts/figtree-600.ttf")), ("/ui.css".into(), repo.join("src/web/static/ui.css"))]; let web = repo.join("src/web/out"); println!("cargo:rerun-if-changed={}", web.display());
    let mut js: Vec<_> = fs::read_dir(&web).expect("Build the pages first: npx tsc -p src/web/tsconfig.json").flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "js")).collect(); js.sort(); assert!(!js.is_empty(), "no built pages"); files.extend(js.into_iter().map(|p| (format!("/{}", p.file_name().unwrap().to_string_lossy()), p)));
    let walls = repo.join("src/web/static/walls"); println!("cargo:rerun-if-changed={}", walls.display()); let listed = repo.join("src/web/ts/walls.ts"); println!("cargo:rerun-if-changed={}", listed.display()); let listed = fs::read_to_string(listed).unwrap(); for e in fs::read_dir(&walls).into_iter().flatten().flatten() { let p = e.path(); if matches!(p.extension().and_then(|x| x.to_str()), Some("png" | "webp")) && listed.contains(&format!("id: \"{}\"", p.file_stem().unwrap().to_string_lossy().trim_end_matches("-s"))) { files.push((format!("/walls/{}", p.file_name().unwrap().to_string_lossy()), p)) } } files.sort();
    let mut code = String::from("pub const FILES: &[(&str, &[u8])] = &[\n"); for (n, p) in &files { println!("cargo:rerun-if-changed={}", p.display()); code += &format!("    ({n:?}, include_bytes!({:?})),\n", p.to_string_lossy()) } fs::write(out.join("web.rs"), code + "];\n").unwrap();
    // icons, version and manifest
    let mut res = vec![0, 0, 0, 0, 32, 0, 0, 0, 0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0]; res.extend([0; 16]); let mut next = 1;
    for (id, name) in [(1, "starzline.ico"), (2, "private.ico")] {
        let p = assets.join(name); println!("cargo:rerun-if-changed={}", p.display()); let ico = fs::read(p).unwrap(); let n = u16::from_le_bytes([ico[4], ico[5]]) as usize; let mut group = ico[..6].to_vec();
        for i in 0..n { let e = &ico[6 + i * 16..22 + i * 16]; let at = |o: usize| u32::from_le_bytes(e[o..o + 4].try_into().unwrap()) as usize; entry(&mut res, 3, next, 1033, &ico[at(12)..at(12) + at(8)]); group.extend(&e[..12]); group.extend(next.to_le_bytes()); next += 1 } entry(&mut res, 14, id, 1033, &group);
    }
    let v: Vec<u16> = version.split('.').map(|x| x.parse().unwrap()).chain(Some(0)).collect(); let mut fixed = vec![]; for x in [0xFEEF04BDu32, 0x10000, (v[0] as u32) << 16 | v[1] as u32, (v[2] as u32) << 16 | v[3] as u32, (v[0] as u32) << 16 | v[1] as u32, (v[2] as u32) << 16 | v[3] as u32, 0x3F, 0, 0x40004, 1, 0, 0, 0] { fixed.extend(x.to_le_bytes()) }
    let strings: Vec<_> = [("CompanyName", "Starzline"), ("FileDescription", "Starzline Browser"), ("FileVersion", &*version), ("InternalName", "Starzline"), ("LegalCopyright", "Copyright (c) 2026 Starzline"), ("OriginalFilename", "Starzline.exe"), ("ProductName", "Starzline Browser"), ("ProductVersion", &*version)].iter().map(|s| text(s.0, s.1)).collect();
    let mut lang = vec![]; u16s(&mut lang, &[0x409, 1200]); entry(&mut res, 16, 1, 1033, &block("VS_VERSION_INFO", &fixed, false, &[block("StringFileInfo", &[], true, &[block("040904B0", &[], true, &strings)]), block("VarFileInfo", &[], true, &[block("Translation", &lang, false, &[])])]));
    println!("cargo:rerun-if-changed=app.manifest"); entry(&mut res, 24, 1, 1033, &fs::read(root.join("app.manifest")).unwrap()); let (r, o) = (out.join("app.res"), out.join("app.o")); fs::write(&r, res).unwrap();
    let ok = Command::new(repo.join(".tools/binutils/windres.exe")).args(["-J", "res", "-O", "coff", "-F", "pe-x86-64"]).arg(&r).arg(&o).status().expect("windres is missing: run tools/setup.ps1"); assert!(ok.success(), "windres failed"); println!("cargo:rustc-link-arg-bins={}", o.display());
    // beside the program: the engine's loader and the tracker-blocking rules
    let beside = out.ancestors().find(|a| a.file_name().is_some_and(|n| n == "build")).and_then(Path::parent).unwrap(); let _ = fs::create_dir_all(beside.join("shield")); for f in ["manifest.json", "rules.json"] { let p = assets.join("shield").join(f); println!("cargo:rerun-if-changed={}", p.display()); fs::copy(p, beside.join("shield").join(f)).unwrap(); }
    let packages = Path::new(&var("CARGO_HOME").unwrap()).join("registry/src"); let loader = fs::read_dir(packages).unwrap().flatten().flat_map(|d| fs::read_dir(d.path()).unwrap().flatten()).map(|d| d.path()).find(|p| p.file_name().unwrap().to_string_lossy().starts_with("webview2-com-sys-0.39")).unwrap().join("x64/WebView2Loader.dll"); let _ = fs::copy(loader, beside.join("WebView2Loader.dll"));
}

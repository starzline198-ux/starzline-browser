//! Turns collected rows or written text into a file. Only document types: Orb can't produce anything that runs.
use crate::core::{Res, shell};
use serde_json::{Map, Value};

pub type Row = Map<String, Value>;
#[derive(Clone)]
pub struct Made { pub name: String, pub bytes: Vec<u8>, pub about: String }

pub fn safe_name(name: &str, ext: &str) -> String {
    let s: String = name.chars().map(|c| if c == '/' || c == '\\' { '-' } else { c }).filter(|c| !"<>:\"|?*".contains(*c) && !c.is_control()).collect();
    let s = match s.rfind('.') { Some(i) => &s[..i], None => &s[..] }; let trim = |c: char| c.is_whitespace() || ".-".contains(c);
    let s: String = s.trim_matches(trim).chars().take(80).collect(); let s = s.trim_matches(trim); let low = s.to_lowercase(); let base = low.split('.').next().unwrap_or("").trim();
    let device = matches!(base, "con" | "prn" | "aux" | "nul") || (base.len() == 4 && (base.starts_with("com") || base.starts_with("lpt")) && base.ends_with(|c: char| c.is_ascii_digit()));
    format!("{}.{ext}", if s.is_empty() || device { "Orb file" } else { s })
}

pub fn from_text(name: &str, content: &str) -> Res<Made> {
    let t = name.trim_end(); let mut ext = t.rsplit_once('.').map(|x| x.1.to_lowercase()).filter(|e| !e.is_empty() && e.bytes().all(|b| b.is_ascii_alphanumeric())).unwrap_or_default();
    if !matches!(ext.as_str(), "txt" | "md" | "csv" | "json" | "html") {
        if !ext.is_empty() && ext.len() < 6 { return Err("Text files can be .txt, .md, .csv, .json or .html. For Excel, use save_data.".into()) }
        ext = "txt".into();
    }
    let safe; let content = if ext == "csv" { safe = tame(content); &safe } else { content };
    Ok(Made { name: safe_name(name, &ext), bytes: utf8(content, ext == "csv"), about: shell::size(content.len() as f64) })
}

pub fn from_rows(name: &str, format: &str, rows: &[Row], columns: &[String]) -> Res<Made> {
    if rows.is_empty() { return Err("There are no rows to save.".into()) }
    let mut all: Vec<&str> = vec![]; for r in rows { for k in r.keys() { if !all.contains(&k.as_str()) { all.push(k) } } }
    let mut cols: Vec<&str> = vec![]; for c in columns { if let Some(a) = all.iter().find(|a| a.to_lowercase() == c.to_lowercase()) && !cols.contains(a) { cols.push(a) } } if cols.is_empty() { cols = all }
    let format = match format.trim_start_matches('.').to_lowercase().as_str() { "" | "xlsx" | "excel" => "xlsx", "csv" => "csv", "json" => "json", "md" | "markdown" => "md", _ => return Err("Use xlsx, csv, json or md.".into()) };
    let bytes = match format {
        "xlsx" => xlsx(rows, &cols),
        "csv" => { let line = |cells: Vec<String>| cells.iter().map(|c| csv(c)).collect::<Vec<_>>().join(",") + "\r\n"; let mut s = line(cols.iter().map(|c| c.to_string()).collect()); for r in rows { s += &line(cols.iter().map(|c| cell(r, c)).collect()) } utf8(&s, true) }
        "json" => { let v: Vec<Row> = rows.iter().map(|r| cols.iter().map(|c| (c.to_string(), r.get(*c).cloned().unwrap_or_else(|| "".into()))).collect()).collect(); serde_json::to_vec_pretty(&v).unwrap_or_default() }
        _ => { let m = |s: &str| s.replace('|', "\\|").replace('\n', " "); let line = |c: Vec<String>| format!("| {} |\n", c.join(" | ")); let mut s = line(cols.iter().map(|c| m(c)).collect()); s += "|"; s += &" --- |".repeat(cols.len()); s += "\n"; for r in rows { s += &line(cols.iter().map(|c| m(&cell(r, c))).collect()) } utf8(&s, false) }
    };
    Ok(Made { name: safe_name(name, format), about: format!("{} row{}, {}", rows.len(), if rows.len() == 1 { "" } else { "s" }, shell::size(bytes.len() as f64)), bytes })
}

fn cell(r: &Row, c: &str) -> String { match r.get(c) { None | Some(Value::Null) => String::new(), Some(Value::String(s)) => s.clone(), Some(v) => v.to_string() } }
/// Excel needs the mark at the start to read accents.
fn utf8(s: &str, mark: bool) -> Vec<u8> { if mark { [b"\xEF\xBB\xBF", s.as_bytes()].concat() } else { s.into() } }
/// The same guard for a table written out as text: every cell is taken apart and written again.
fn tame(s: &str) -> String {
    let (mut out, mut cell, mut quoted, mut it) = (String::new(), String::new(), false, s.chars().peekable());
    while let Some(c) = it.next() { match c { '"' if quoted && it.peek() == Some(&'"') => { it.next(); cell.push('"') } '"' if quoted || cell.is_empty() => quoted = !quoted, ',' | ';' | '\t' | '\n' if !quoted => { let end = if cell.ends_with('\r') && c == '\n' { cell.pop(); "\r" } else { "" }; out += &csv(&std::mem::take(&mut cell)); out += end; out.push(c) } _ => cell.push(c) } }
    out + &csv(&cell)
}
fn csv(s: &str) -> String {
    // text from a website that starts like a formula would run when the file is opened in a spreadsheet
    let number = || { let n = s.strip_prefix(['-', '+']).unwrap_or(s); let n = n.strip_suffix('%').unwrap_or(n); !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ',') };
    let s = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) && !number() { format!("'{s}") } else { s.into() };
    if s.contains([',', ';', '\t', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
}
/// Whether Excel can hold this as a number without changing how it looks: no leading zeros, not too many digits.
fn plain_number(s: &str) -> bool {
    let n = s.strip_prefix('-').unwrap_or(s); let (whole, part) = n.split_once('.').map_or((n, None), |(a, b)| (a, Some(b))); let digits = |s: &str, max| !s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_digit());
    digits(whole, 15) && (whole == "0" || !whole.starts_with('0')) && part.is_none_or(|p| digits(p, 10))
}

/// A plain, valid Excel workbook. Cells are stored as text or numbers, never as formulas.
fn xlsx(rows: &[Row], cols: &[&str]) -> Vec<u8> {
    let esc = |s: &str| crate::core::bookmarks::escape(&s.chars().filter(|&c| c >= ' ' && c != '\u{fffe}' && c != '\u{ffff}' || c == '\t' || c == '\n' || c == '\r').take(32000).collect::<String>());
    let letters = |i: usize| { let mut s = String::new(); let mut i = i + 1; while i > 0 { s.insert(0, (b'A' + ((i - 1) % 26) as u8) as char); i = (i - 1) / 26 } s };
    const H: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>"; const NS: &str = "http://schemas.openxmlformats.org"; const APP: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";
    let mut s = format!("{H}<worksheet xmlns=\"{NS}/spreadsheetml/2006/main\"><sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/></sheetView></sheetViews><cols>");
    for (i, c) in cols.iter().enumerate() { let w = rows.iter().take(200).map(|r| cell(r, c).chars().count()).chain([c.chars().count()]).max().unwrap_or(0) + 2; s += &format!("<col min=\"{0}\" max=\"{0}\" width=\"{1}\" customWidth=\"1\"/>", i + 1, w.clamp(10, 60)) }
    s += "</cols><sheetData>";
    let mut line = |n: usize, cells: Vec<String>, head: bool| {
        s += &format!("<row r=\"{n}\">");
        for (i, c) in cells.iter().enumerate() { let at = format!("{}{n}", letters(i)); if !head && plain_number(c) { s += &format!("<c r=\"{at}\"><v>{c}</v></c>") } else { s += &format!("<c r=\"{at}\" t=\"inlineStr\"{}><is><t xml:space=\"preserve\">{}</t></is></c>", if head { " s=\"1\"" } else { "" }, esc(c)) } }
        s += "</row>";
    };
    line(1, cols.iter().map(|c| c.to_string()).collect(), true); for (i, r) in rows.iter().enumerate() { line(i + 2, cols.iter().map(|c| cell(r, c)).collect(), false) }
    s += &format!("</sheetData><autoFilter ref=\"A1:{}{}\"/></worksheet>", letters(cols.len() - 1), rows.len() + 1);
    let rel = |id: u32, kind: &str, to: &str| format!("<Relationship Id=\"rId{id}\" Type=\"{NS}/officeDocument/2006/relationships/{kind}\" Target=\"{to}\"/>"); let rels = |x: String| format!("{H}<Relationships xmlns=\"{NS}/package/2006/relationships\">{x}</Relationships>");
    zip(&[
        ("[Content_Types].xml", format!("{H}<Types xmlns=\"{NS}/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"{APP}.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"{APP}.worksheet+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"{APP}.styles+xml\"/></Types>")),
        ("_rels/.rels", rels(rel(1, "officeDocument", "xl/workbook.xml"))),
        ("xl/workbook.xml", format!("{H}<workbook xmlns=\"{NS}/spreadsheetml/2006/main\" xmlns:r=\"{NS}/officeDocument/2006/relationships\"><sheets><sheet name=\"Data\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>")),
        ("xl/_rels/workbook.xml.rels", rels(rel(1, "worksheet", "worksheets/sheet1.xml") + &rel(2, "styles", "styles.xml"))),
        ("xl/styles.xml", format!("{H}<styleSheet xmlns=\"{NS}/spreadsheetml/2006/main\"><fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border/></borders><cellStyleXfs count=\"1\"><xf/></cellStyleXfs><cellXfs count=\"2\"><xf fontId=\"0\" xfId=\"0\"/><xf fontId=\"1\" xfId=\"0\" applyFont=\"1\"/></cellXfs></styleSheet>")),
        ("xl/worksheets/sheet1.xml", s),
    ])
}

fn crc32(b: &[u8]) -> u32 { let mut c = !0u32; for x in b { c ^= *x as u32; for _ in 0..8 { c = if c & 1 == 1 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 } } } !c }
/// A zip whose parts are stored as they are. Excel reads it like any other, and it saves carrying a compressor.
fn zip(parts: &[(&str, String)]) -> Vec<u8> {
    let (mut out, mut dir) = (Vec::new(), Vec::new());
    for (name, data) in parts {
        let at = out.len() as u32; let mut head = Vec::new(); for n in [20u16, 0x800, 0, 0, 0x21] { head.extend(n.to_le_bytes()) } // version, UTF-8 names, stored, midnight, 1 January 1980
        for n in [crc32(data.as_bytes()), data.len() as u32, data.len() as u32] { head.extend(n.to_le_bytes()) } head.extend((name.len() as u16).to_le_bytes()); head.extend(0u16.to_le_bytes());
        out.extend(b"PK\x03\x04"); out.extend(&head); out.extend(name.as_bytes()); out.extend(data.as_bytes());
        dir.extend(b"PK\x01\x02"); dir.extend(20u16.to_le_bytes()); dir.extend(&head); dir.extend([0u8; 10]); dir.extend(at.to_le_bytes()); dir.extend(name.as_bytes());
    }
    let (at, n) = (out.len() as u32, parts.len() as u16); out.extend(&dir); out.extend(b"PK\x05\x06"); out.extend([0u8; 4]); out.extend(n.to_le_bytes()); out.extend(n.to_le_bytes()); out.extend((dir.len() as u32).to_le_bytes()); out.extend(at.to_le_bytes()); out.extend(0u16.to_le_bytes()); out
}

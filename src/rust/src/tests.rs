//! The C# version's unit tests, case for case, so both versions are held to the same behaviour.
use crate::ai::files::{self, Row};
use crate::core::{bookmarks::{self, Bookmark}, downloads, favicons, history, new_id, omnibox::{self, resolve}, paths, settings, suggest};
use crate::import;
use serde_json::{Value, json};
use std::path::PathBuf;

/// A throwaway profile. Settings and files are per thread, and each test has its own thread.
struct Profile(PathBuf);
impl Profile { fn new() -> Self { let d = std::env::temp_dir().join(format!("starzline-unit-{}", new_id())); paths::init(d.to_str()).unwrap(); settings::load(); bookmarks::load(); history::open(); downloads::load(); Self(d) } }
impl Drop for Profile { fn drop(&mut self) { history::close(); let log = std::fs::read_to_string(self.0.join("starzline.log")).unwrap_or_default(); if !log.is_empty() { println!("log: {log}") } let _ = std::fs::remove_dir_all(&self.0); } }

#[test]
fn address_bar_tells_addresses_from_searches() {
    let _p = Profile::new();
    for (t, search, url) in [("example.com", false, "https://example.com"), ("http://example.com/a b", false, "http://example.com/a"), ("localhost:3000", false, "http://localhost:3000"), ("192.168.1.1", false, "http://192.168.1.1"), ("how tall is everest", true, ""), ("what is node.js", true, ""), ("node.js", true, ""), ("3.14", true, ""), ("cats", true, ""), ("c# tutorial", true, ""), ("example.com cheap flights", true, ""), ("bbc.co.uk/news", false, "https://bbc.co.uk/news"), ("مرحبا بالعالم", true, ""), ("starzline://settings", false, "starzline://settings/"), ("site:example.com lamps", true, ""), ("C:\\a.html", false, "file:///C:/a.html"), ("note: buy milk", true, ""), ("a@b.com", true, ""), ("[::1]:80/x", false, "http://[::1]/x"), ("256.1.1.1", true, "")] {
        let r = resolve(t, false); assert_eq!(r.search, search, "{t} as a search"); assert!(r.url.starts_with(if search { "https://www.google.com/search?" } else { url }), "{t} went to {}", r.url);
    }
    assert_eq!(resolve("example", true).url, "https://www.example.com/");
}
#[test]
fn script_addresses_never_run() { let _p = Profile::new(); for t in ["javascript:alert(1)", " JavaScript:alert(1)", "vbscript:x", "data:text/html,<script>1</script>"] { let u = resolve(t, false).url; assert!(u.starts_with("https://www.google.com/search?"), "{t} became {u}") } }
#[test]
fn searches_are_encoded() { let _p = Profile::new(); let u = resolve("a&b=c #1 +2", false).url; assert!(u.ends_with("a%26b%3Dc+%231+%2B2"), "{u}") }
#[test]
fn short_addresses() { for (u, want) in [("https://www.example.com/", "example.com"), ("https://a.com:8080/x?y#z", "a.com:8080/x?y#z"), ("starzline://settings/#privacy", "starzline://settings"), ("starzline://newtab/", ""), ("about:blank", "about:blank")] { assert_eq!(omnibox::display(u), want) } }
#[test]
fn suggestions_never_send_addresses_or_emails() { let _p = Profile::new(); assert!(!suggest::may_send("me@example.com")); assert!(!suggest::may_send("https://bank.example/x")); assert!(suggest::may_send("lamps")); }
#[test]
fn suggestions_come_from_the_chosen_search_engine_only() { let _p = Profile::new(); assert!(suggest::source().unwrap().contains("google.com")); settings::set("searchEngine", json!("duckduckgo")).unwrap(); assert!(suggest::source().unwrap().starts_with("https://duckduckgo.com/")); settings::set("searchEngine", json!("custom")).unwrap(); assert!(suggest::source().is_none() && !suggest::may_send("lamps")); }
#[test]
fn settings_refuse_nonsense() {
    let _p = Profile::new();
    assert!(settings::set("theme", json!("pink")).is_err()); assert!(settings::set("nothing", json!(1)).is_err()); assert!(settings::set("window", json!([1])).is_err()); assert!(settings::set("showHome", json!("maybe")).is_err());
    settings::set("suspendMinutes", json!(0)).unwrap(); assert_eq!(settings::cur().suspend_minutes, 1); settings::set("theme", json!("dark")).unwrap(); settings::flush(); assert!(std::fs::read_to_string(paths::file("settings.json")).unwrap().contains("dark"));
}
#[test]
fn reads_a_profile_from_the_first_version() {
    let p = Profile::new(); std::fs::write(p.0.join("settings.json"), r#"{"theme":"light","tabStyle":"attached","aiBaseUrl":null,"shortcuts":[{"id":"1","title":null,"url":"https://a.example/"}],"keys":{"newTab":"Ctrl+Y"},"window":[1.5,2.0,900.0,700.0,1.0],"gone":3}"#).unwrap(); settings::load();
    let s = settings::cur(); assert_eq!((s.theme.as_str(), s.tab_style.as_str(), s.shortcuts.len()), ("light", "attached", 1)); assert_eq!(s.window.as_ref().unwrap()[2], 900.0); drop(s); assert_eq!(crate::core::commands::owner("Ctrl+Y").as_deref(), Some("newTab")); assert_eq!(crate::core::commands::owner("Ctrl+T"), None); assert_eq!(crate::core::commands::owner("Ctrl+3").as_deref(), Some("tab3"));
}
#[test]
fn one_odd_setting_does_not_cost_the_rest() { let p = Profile::new(); std::fs::write(p.0.join("settings.json"), r#"{"theme":"light","suspendMinutes":"soon","showHome":false}"#).unwrap(); settings::load(); let s = settings::cur(); assert_eq!((s.theme.as_str(), s.suspend_minutes, s.show_home), ("light", 5, false)); }
#[test]
fn a_damaged_file_falls_back_to_the_backup() {
    let p = Profile::new(); settings::set("theme", json!("light")).unwrap(); settings::flush(); settings::set("theme", json!("dark")).unwrap(); settings::flush();
    std::fs::write(p.0.join("settings.json"), "{\"theme\":\"da").unwrap(); settings::load(); assert_ne!(settings::cur().theme, "system", "settings were lost");
}
#[test]
fn bookmarks_add_move_edit_search_and_out_and_back() {
    let _p = Profile::new(); let folder = bookmarks::add("Work <&>", None, "bar").unwrap(); let b = bookmarks::add("Docs \"one\"", Some("https://docs.example/?a=1&b=2"), "bar").unwrap();
    bookmarks::move_to(&b.id, &folder.id, 0); assert_eq!(bookmarks::root().parent_of(&b.id).unwrap().id, folder.id); bookmarks::move_to(&folder.id, &folder.id, 0); assert!(bookmarks::root().find(&folder.id).is_some(), "a folder vanished into itself"); assert_eq!(bookmarks::search("docs", 10).len(), 1);
    assert!(bookmarks::add("x", Some("javascript:1"), "bar").is_err()); assert!(bookmarks::edit(&b.id, None, Some("nope")).is_err());
    let back = bookmarks::parse_html(&bookmarks::to_html()); let mut all: Vec<&Bookmark> = vec![]; back.walk(&mut all); assert!(all.iter().any(|x| x.address() == b.address() && x.title == b.title), "bookmark lost in the file"); let f = all.iter().find(|x| x.is_folder() && x.title == "Work <&>").expect("folder lost"); assert_eq!(f.kids().len(), 1, "bookmark left its folder");
    bookmarks::remove(&folder.id); assert!(bookmarks::by_url(b.address()).is_none());
}
#[test]
fn history_search_delete_clear() {
    let _p = Profile::new(); history::add("https://a.example/lamp", "Big lamp", true); history::add("https://b.example/", "Chairs", false); let find = |t: &str| history::search(t, 0, 0, 10, 0);
    assert_eq!(find("lamp").len(), 1); assert_eq!(find("LAMP big").len(), 1); assert_eq!(find("%").len(), 0); history::delete_visit(find("lamp")[0].id); assert_eq!(find("lamp").len(), 0); assert_eq!(history::suggest("lamp", 5).len(), 0, "still suggested"); history::clear(0, 0); assert_eq!(history::recent(10).len(), 0); assert!(!history::recordable("starzline://settings/"));
}
#[test]
fn downloads_never_overwrite() {
    let p = Profile::new(); std::fs::write(p.0.join("a.txt"), "1").unwrap(); let f = downloads::free_path(&p.0, "a.txt"); assert_eq!(f, p.0.join("a (1).txt"));
    for n in ["..\\..\\evil.txt", "C:\\Windows\\x", "../x", "..", "a:b", ""] { let f = downloads::free_path(&p.0, n); assert_eq!(f.parent(), Some(p.0.as_path()), "{n} escaped to {}", f.display()) }
}
#[test]
fn orb_files_names_types_and_formulas() {
    let _p = Profile::new();
    for n in ["..\\..\\x", "C:\\Windows\\x", "con", "a/b", "", "x\0y", "COM1", "nul.txt"] { let s = files::safe_name(n, "csv"); assert!(s.ends_with(".csv") && !s.starts_with('.') && !s.contains(['/', '\\', ':', '\0']) && !s.to_lowercase().starts_with("con.") && !s.to_lowercase().starts_with("com1."), "{n} became {s}") }
    for e in ["run.bat", "x.exe", "x.ps1", "x.lnk"] { assert!(files::from_text(e, "x").is_err(), "{e} was accepted") }
    let row = |v: Value| -> Row { v.as_object().unwrap().clone() }; let rows = [row(json!({"Name": "=HYPERLINK(\"http://x\")", "Price": "-4.5", "Note": "a,\"b\"\nc"})), row(json!({"Name": "Zoë <b>", "Price": "007", "Extra": "\u{1}x"}))];
    let csv = String::from_utf8(files::from_rows("t", "csv", &rows, &[]).unwrap().bytes).unwrap(); assert!(csv.contains("'=HYPERLINK"), "formula left live"); assert!(csv.contains(",-4.5,"), "a number was changed");
    let x = files::from_rows("t", "xlsx", &rows, &[]).unwrap(); let s = String::from_utf8_lossy(&x.bytes); assert!(!s.contains("<f>")); assert!(s.contains(">007<") && !s.contains("<v>007")); assert!(!s.contains('\u{1}') || !s.contains("\u{1}x"), "a character Excel refuses");
    if let Ok(to) = std::env::var("STARZLINE_XLSX") { std::fs::write(to, &x.bytes).unwrap() }
    let j: Value = serde_json::from_slice(&files::from_rows("t", "json", &rows, &["price".into()]).unwrap().bytes).unwrap(); assert_eq!(j[0], json!({"Price": "-4.5"}));
}
#[test]
fn memory_figures_are_real() { let all = crate::memory::all(); let me = all[&std::process::id()]; assert!(me.private > 100_000 && me.private < 2_000_000_000, "{me:?}"); assert!(crate::memory::tree(&all, &[me.pid]).iter().any(|p| p.pid == me.pid)); let (t, a) = crate::memory::system(); assert!(t > a && a > 0); }
/// Needs the files tests/unit/fixtures.mjs makes: a throwaway Chrome profile and a Firefox one.
#[test]
fn moving_in_from_chrome_and_firefox() {
    let Ok(fx) = std::env::var("STARZLINE_FIXTURES") else { println!("skipped: STARZLINE_FIXTURES isn't set"); return }; let fx = PathBuf::from(fx); let p = Profile::new(); let want = import::Want { bookmarks: true, history: true, downloads: true, shortcuts: true };
    let found = import::find_in(&fx.join("local"), &fx.join("roaming")); let c = found.iter().find(|x| x.browser == "Google Chrome").unwrap(); let r = import::run(c, want); assert_eq!((r.problems.len(), r.bookmarks, r.history), (0, 3, 3), "{r:?}");
    assert_eq!(history::search("Visited alpha é", 0, 0, 5, 0).len(), 1); assert!((history::recent(1)[0].time - crate::core::now()).abs() < 86_400_000 * 30); let soup = bookmarks::by_url("https://example.org/soup").unwrap(); assert_eq!(bookmarks::root().parent_of(&soup.id).unwrap().title, "Recipes");
    let again = import::run(c, want); assert_eq!((again.bookmarks, again.history), (0, 0), "doubled"); let f = import::run(found.iter().find(|x| x.firefox).unwrap(), want); assert_eq!((f.bookmarks, f.history), (1, 1)); assert!(!std::fs::read_dir(&p.0).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("import-")), "temporary copies left behind");
}

/// Pages label their requests with numbers, and the answer has to carry exactly the same one.
#[test] fn numbers_survive_json_exactly() {
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    for _ in 0..20_000 { x ^= x << 13; x ^= x >> 7; x ^= x << 17; let f = (x >> 11) as f64 / (1u64 << 53) as f64; let v: serde_json::Value = serde_json::from_str(&format!("{f:?}")).unwrap(); assert_eq!(v.as_f64(), Some(f)); }
}

#[test] fn the_sharpest_suitable_icon_comes_first() {
    let mut l: Vec<_> = [("16", 16), ("ico", 0), ("180", 180), ("32", 32), ("svg", 999), ("96", 96), ("96", 96)].map(|(u, w)| favicons::Offer { url: u.into(), wide: w }).into(); favicons::rank(&mut l);
    assert_eq!(l.iter().map(|o| o.url.as_str()).collect::<Vec<_>>(), ["96", "180", "svg", "ico", "32", "16"]);
}
#[test] fn data_addresses_are_read() {
    for t in ["", "a", "ab", "abc", "Sam Ågren <svg/>"] { let b = favicons::base64(t.as_bytes()); assert_eq!(favicons::unbase64(b.as_bytes()).unwrap(), t.as_bytes()); assert_eq!(favicons::data_url(&format!("data:text/plain;base64,{b}")).unwrap(), t.as_bytes()); }
    assert_eq!(favicons::data_url("data:image/svg+xml,%3Csvg/%3e 5%").unwrap(), b"<svg/> 5%"); assert!(favicons::data_url("https://x.com/a,b").is_none()); assert!(favicons::unbase64(b"!!").is_none());
}

#[test]
fn google_accounts_are_read_only_from_googles_own_pages() {
    use crate::core::accounts::*;
    for u in ["https://www.google.com/", "https://mail.google.com/mail/u/1/#inbox", "https://myaccount.google.com/?x=1"] { assert!(shows_account(u), "{u}") }
    for u in ["http://www.google.com/", "https://sites.google.com/view/x", "https://docs.google.com/", "https://www.google.com.evil.example/", "https://evil.example/www.google.com", "https://www.google.com@evil.example/", "starzline://newtab"] { assert!(!shows_account(u), "{u}") }
    assert_eq!(picture_url("https://lh3.googleusercontent.com/ogw/abc=s32-c-mo").as_deref(), Some("https://lh3.googleusercontent.com/ogw/abc=s96-c"));
    for u in ["http://lh3.googleusercontent.com/a", "https://evil.example/a=s32", "https://googleusercontent.com.evil.example/a", "https://evilgoogleusercontent.com/a", ""] { assert_eq!(picture_url(u), None, "{u}") }
    assert_eq!(address("https://mail.google.com/mail/", "a+b&c@example.com"), "https://mail.google.com/mail/?authuser=a%2Bb%26c%40example.com");
    assert_eq!(letter(&Account { email: "kim@example.com".into(), ..Default::default() }), "K");
}

#[test]
fn password_files_are_read_and_kept_to_their_own_sites() {
    use crate::core::passwords::*;
    let (l, left) = read("\u{feff}name,url,username,password,note\r\nShop,https://www.shop.example/login?next=/,sam,\"a,b\"\"c\nd\",\r\nPlain,http://old.example/,sam,x,\nApp,android://abc@com.app/,sam,x,\nOdd,https://shop.example:8443/,kim,y,hello\nNone,https://empty.example/,sam,,\n").unwrap();
    assert_eq!((l.len(), left), (2, 3)); assert_eq!((l[0].site.as_str(), l[0].user.as_str()), ("https://www.shop.example", "sam")); assert_eq!(l[1].site, "https://shop.example:8443");
    assert!(read("a,b,c\n1,2,3").is_err() && read("").is_err()); assert_eq!(read("\"url\",\"username\",\"password\",\"httpRealm\"\n\"https://fox.example\",\"a\",\"b\",\n").unwrap().0.len(), 1);
    for (u, want) in [("https://a.example/x?y#z", Some("https://a.example")), ("http://a.example/", None), ("starzline://settings", None), ("https://a.example@evil.example/", Some("https://evil.example")), ("data:text/html,hi", None), ("https://A.Example:443/", Some("https://a.example"))] { assert_eq!(site(u).as_deref(), want, "{u}") }
    let f = fill("https://a.example", "sam", "\"});alert(1)//</script>"); assert!(f.contains(r#"put(pw,"\"});alert(1)//</script>")"#), "a password can't break out of the script");
}

#[test]
fn settings_are_only_written_into_a_page_a_tab_is_opening() {
    use crate::engine::pages::told; let _p = Profile::new(); assert!(told("", true) && told("starzline://settings/", true) && told("about:blank", true)); assert!(!told("https://example.com/", true) && !told("", false) && !told("starzline://settings/", false));
}
#[test]
fn a_long_site_name_keeps_the_end_that_says_whose_it_is() { assert_eq!(omnibox::short_host("example.com"), "example.com"); let s = omnibox::short_host("accounts.google.com.sign-in.long-enough-to-be-cut.evil.example"); assert!(s.starts_with('…') && s.ends_with(".evil.example") && !s.contains("google") && s.chars().count() == 42, "{s}") }
#[test]
fn only_png_icons_are_opened_here() { use crate::core::favicons::is_png; assert!(is_png(b"\x89PNG\r\n\x1a\nrest")); for b in [&b"GIF89a"[..], b"\0\0\x01\0", b"II*\0", b"\xff\xd8\xff", b"RIFF", b"\x89PNG", b""] { assert!(!is_png(b)) } }
#[test]
fn a_table_written_as_text_has_no_live_formulas() {
    let made = |s: &str| String::from_utf8(crate::ai::files::from_text("t.csv", s).unwrap().bytes).unwrap().replace('\u{feff}', "");
    assert_eq!(made("Name,Moons\r\n=1+1,-5\r\n\"=cmd|x\",\"a,\"\"b\"\"\"\n@x;+1"), "Name,Moons\r\n'=1+1,-5\r\n'=cmd|x,\"a,\"\"b\"\"\"\n'@x;+1");
}
#[test]
fn an_extension_says_plainly_how_much_it_can_reach() {
    use crate::engine::extensions::Found; let ask = |m: serde_json::Value| { let d = std::env::temp_dir().join(format!("sz-ext-{}", crate::core::new_id())); std::fs::create_dir_all(&d).unwrap(); std::fs::write(d.join("manifest.json"), m.to_string()).unwrap(); let r = Found::read(&d, "").unwrap().access(); let _ = std::fs::remove_dir_all(&d); r.join("; ") };
    let m = |h: &str| serde_json::json!({"name": "x", "version": "1", "manifest_version": 3, "host_permissions": [h]});
    for h in ["<all_urls>", "*://*/*", "https://*/*", "*://*.com/*"] { assert!(ask(m(h)).starts_with("Read and change everything on every website"), "{h}") } let one = ask(m("https://*.example.com/*")); assert!(one.contains("what's on example.com") && !one.contains("every"), "{one}");
    let mut later = m("https://example.com/*"); later["optional_host_permissions"] = serde_json::json!(["<all_urls>"]); assert!(ask(later).contains("Ask for more than this later"));
}

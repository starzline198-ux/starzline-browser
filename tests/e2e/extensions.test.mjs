import { test, before, after } from "node:test"; import assert from "node:assert/strict"; import { existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs"; import { dirname, join } from "node:path"; import { tmpdir } from "node:os"; import { Browser, site, until, sleep } from "./harness.mjs";
// a made-up Chrome profile with made-up extensions: the real browsers on this PC are never read
const fake = mkdtempSync(join(tmpdir(), "starzline-chrome-")), chrome = join(fake, "Google/Chrome/User Data/Default"), ID = c => c.repeat(32), put = (f, t) => { mkdirSync(dirname(f), { recursive: true }); writeFileSync(f, typeof t === "string" ? t : JSON.stringify(t)); };
const ext = (id, version, manifest, files = {}) => { const d = join(chrome, "Extensions", id, version + "_0"); put(join(d, "manifest.json"), { manifest_version: 3, version, ...manifest }); put(join(d, "_metadata/verified_contents.json"), "{}"); for (const [f, t] of Object.entries(files)) put(join(d, f), t); return d; };
put(join(chrome, "Preferences"), { extensions: { settings: {} } }); put(join(chrome, "Bookmarks"), { roots: { bookmark_bar: { type: "folder", name: "bar", children: [] }, other: { type: "folder", name: "other", children: [] } } });
const night = ext(ID("a"), "2.0", { name: "Night Pages", permissions: ["tabs", "storage"], host_permissions: ["<all_urls>"], action: { default_popup: "popup.html" }, options_page: "options.html", content_scripts: [{ matches: ["<all_urls>"], js: ["page.js"] }] }, {
  "page.js": "document.documentElement.dataset.night = 'on';", "popup.html": "<!doctype html><meta charset=utf-8><title>Night pop-up</title><style>body{width:220px;height:120px}</style><p id=p>…</p><script src=popup.js></script>", "options.html": "<!doctype html><title>Night settings</title>",
  "popup.js": "Promise.all([chrome.tabs.query({ active: true, currentWindow: true }), chrome.tabs.query({ active: true, lastFocusedWindow: true }), chrome.tabs.query({})]).then(([a, b, all]) => { const u = l => l.map(t => t.windowId + ' ' + t.url).join(', '); p.textContent = JSON.stringify({ current: u(a), focused: u(b), all: u(all) }); });" });
ext(ID("b"), "1.0", { name: "Safe Wallet" }); ext(ID("c"), "1.0", { name: "Old Thing", manifest_version: 2 }); ext(ID("d"), "1.0", { name: "Broken", content_scripts: [{ matches: ["not a site"], js: ["gone.js"] }] });
let b, s, n; const exts = () => b.call(n, "extensions");
before(async () => { s = await site(); process.env.LOCALAPPDATA = fake; b = await new Browser().start(["starzline://extensions"]); n = await b.page("starzline://extensions"); }); after(async () => { await b.stop().catch(() => {}); b.clean(); s.close(); rmSync(fake, { recursive: true, force: true }); });

test("lists what the other browser has, ticking only the safe ones", async () => {
  b.open("starzline://settings"); const p = await b.page("starzline://settings"); const tick = name => p.locator("label.ext", { hasText: name }).locator("input"); await tick("Night Pages").waitFor({ timeout: 15000 });
  assert.equal(await tick("Night Pages").isChecked(), true); assert.equal(await tick("Safe Wallet").isChecked(), false); assert.equal(await tick("Old Thing").isDisabled(), true); await tick("Broken").check();
  await p.locator("button", { hasText: "Bring it over" }).click(); await p.locator("[role=status]", { hasText: "1 extension" }).waitFor({ timeout: 20000 }); assert.match(await p.locator("[role=status]", { hasText: "1 extension" }).textContent(), /Broken: The engine didn't accept it/);
});
test("the copy works and the original isn't touched", async () => {
  const l = await exts(); assert.deepEqual(l.map(x => [x.name, x.version, x.on, x.popup, x.options]), [["Night Pages", "2.0", true, true, true]]); assert.equal(l[0].access[0], "Read and change everything on every website you visit");
  b.open(s.url("/one")); const p = await b.page("/one"); await until(() => p.evaluate(() => document.documentElement.dataset.night === "on"), "the extension to run"); assert.ok(existsSync(join(night, "_metadata/verified_contents.json"))); assert.deepEqual(readdirSync(join(b.dir, "Extensions")).length, 1);
});
test("the puzzle button opens a pop-up that knows which page is in front", async () => {
  b.open(s.url("/two"), s.url("/one?front")); await b.page("/one?front"); await sleep(600); await b.click("Extensions"); await until(() => b.ui("has", { name: "Night Pages" }), "the list"); await b.click("Night Pages"); const p = await b.page("chrome-extension://"); await until(async () => (await p.textContent("#p")).startsWith("{"), "the pop-up to load"); const saw = JSON.parse(await p.textContent("#p")); assert.match(saw.current, /\/one\?front$/); assert.match(saw.focused, /\/one\?front$/);
  await sleep(700); const size = await p.evaluate(() => [innerWidth, innerHeight]); assert.ok(size[0] >= 220 && size[0] < 300 && size[1] >= 120 && size[1] < 200, "size " + size); await b.shot(join(b.dir, "popup.png")).catch(() => {}); await p.evaluate(() => setTimeout(() => window.close(), 50)); await until(() => !b.pages().some(x => x.url().startsWith("chrome-extension://")), "closed itself");
});
test("pinned extensions sit in the toolbar", async () => {
  await b.click("Extensions"); await until(() => b.ui("has", { name: "Pin Night Pages" }), "pin"); await b.click("Pin Night Pages"); await until(() => b.ui("has", { name: "Unpin Night Pages" }), "pinned"); await b.ui("keys", { keys: "esc" }); await until(async () => !(await b.ui("has", { name: "Manage extensions" })), "closed"); assert.ok(await b.ui("has", { name: "Night Pages" }));
});
test("can be turned off and removed", async () => {
  const [x] = await exts(); await b.call(n, "extensions.toggle", { id: x.id, on: false }); assert.equal((await exts())[0].on, false); await b.call(n, "extensions.remove", { id: x.id }); assert.deepEqual(await exts(), []); assert.deepEqual(readdirSync(join(b.dir, "Extensions")), []); assert.ok(existsSync(join(night, "manifest.json")));
});
test("nothing went wrong behind the scenes", () => assert.equal(b.log(), ""));

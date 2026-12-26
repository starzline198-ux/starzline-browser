import { test, before, after } from "node:test"; import assert from "node:assert/strict"; import { existsSync, readFileSync } from "node:fs"; import { join } from "node:path"; import { Browser, site, until, sleep } from "./harness.mjs";
let b, s; before(async () => { s = await site(); b = await new Browser().start([s.url("/one")]); await b.page("/one"); }); after(async () => { await b.stop().catch(() => {}); if (process.env.SHOW_LOG) console.log(b.log()); b.clean(); s.close(); });
const names = async () => (await b.tabs()).map(t => t.name), active = async () => (await b.tabs()).find(t => t.on)?.name;

test("loads a website and shows it in the tab", async () => { await until(async () => (await active()) === "Page one", "tab title"); });
test("follows links, then goes back and forward", async () => {
  await (await b.page("/one")).click("#n"); await until(async () => (await active()) === "Page two", "page two"); await until(() => b.ui("enabled", { name: "Back" }), "Back enabled"); await b.click("Back"); await until(async () => (await active()) === "Page one", "back"); await b.click("Forward"); await until(async () => (await active()) === "Page two", "forward");
});
test("the address bar opens addresses and searches Google for words", async () => { await b.go(s.url("/typed")); await until(async () => (await active()) === "Page typed", "typed address"); await b.go("best desk lamps"); const g = await until(() => b.pages().find(p => /google\.[a-z.]+\/(search|sorry)/.test(p.url())), "Google"); assert.match(decodeURIComponent(g.url()), /best[+ ]desk[+ ]lamps/); });
test("tabs open, switch, reopen and are independent", async () => {
  b.open(s.url("/three"), s.url("/four")); await until(async () => (await names()).includes("Page four") && (await names()).includes("Page three"), "both tabs"); await b.click("Page three"); await until(async () => (await active()) === "Page three", "switch"); await b.ui("keys", { keys: "ctrl+w" }); await until(async () => !(await names()).includes("Page three"), "closed"); await b.ui("keys", { keys: "ctrl+shift+t" }); await until(async () => (await active()) === "Page three", "reopened");
});
test("keyboard shortcuts work while a web page has focus", async () => {
  const n = (await b.tabs()).length; await (await b.page("/three")).click("#t"); await b.ui("keys", { keys: "ctrl+t" }); await until(async () => (await b.tabs()).length === n + 1, "Ctrl+T"); await b.ui("keys", { keys: "ctrl+1" }); await until(async () => (await b.tabs())[0].on, "Ctrl+1"); await b.ui("keys", { keys: "ctrl+tab" }); await until(async () => (await b.tabs())[1].on, "Ctrl+Tab").catch(async e => { throw new Error(e.message + " " + JSON.stringify(await b.tabs())); }); await b.ui("keys", { keys: "ctrl+9" }); await until(async () => (await b.tabs()).at(-1).on, "Ctrl+9"); await b.ui("keys", { keys: "ctrl+w" });
});
test("links that ask for a new window open a tab, and unasked pop-ups are blocked", async () => { b.open(s.url("/popup")); const p = await b.page("/popup"); await until(() => b.ui("has", { name: "Blocked a pop-up from 127.0.0.1" }), "pop-up notice"); await p.click("#l"); await until(async () => (await active()) === "Page two", "new tab"); assert.equal(b.pages().filter(x => x.url().includes("two?auto")).length, 0); });
test("websites can't reach browser pages", async () => {
  b.open(s.url("/evil")); const p = await b.page("/evil"); await sleep(400); assert.equal(await p.evaluate(() => typeof chrome.webview === "undefined" ? "none" : (chrome.webview.postMessage({ id: 1, cmd: "history", args: {} }), "sent")).then(async r => { await sleep(300); return r; }) === "sent" ? await p.evaluate(() => window.leak ?? "nothing came back") : "nothing came back", "nothing came back");
  assert.equal(await p.evaluate(() => window.imgBlocked), 1); assert.ok(!p.frames().some(f => f.url().startsWith("starzline:"))); await p.evaluate(() => document.querySelector('#s').click()); await sleep(400); assert.match(p.url(), /\/evil$/);
});
test("bookmarks, history and settings are saved", async () => {
  b.open(s.url("/keep")); await b.page("/keep"); await until(async () => (await active()) === "Page keep", "page"); await b.ui("keys", { keys: "ctrl+d" }); await until(() => b.ui("has", { name: "Bookmark added" }), "bookmark panel"); await b.click("Done"); await b.click("Settings"); const p = await b.page("starzline://settings"); await b.call(p, "settings.set", { key: "accent", value: "vega" }); await assert.rejects(b.call(p, "settings.set", { key: "accent", value: "nope" }));
  const h = await b.call(p, "history", { text: "keep" }); assert.equal(h[0].title, "Page keep"); assert.equal((await b.call(p, "bookmarks")).bar.children[0].url, s.url("/keep"));
});
test("downloads finish, and can be paused, resumed and cancelled", async () => {
  b.open(s.url("/dl")); const p = await b.page("/dl"); await p.click("#d"); await until(() => existsSync(join(b.dir, "hello.bin")) && readFileSync(join(b.dir, "hello.bin"), "utf8") === "hello", "file"); await p.click("#sd"); await b.click("Settings"); const st = await b.page("starzline://settings"), slow = async () => (await b.call(st, "downloads")).find(d => d.name === "slow.bin");
  await until(async () => (await slow())?.state === "active" && (await slow()).done > .02, "progress"); const id = (await slow()).id; await b.call(st, "downloads.do", { id, action: "pause" }); await until(async () => (await slow()).state === "paused", "paused"); await b.call(st, "downloads.do", { id, action: "resume" }); await until(async () => (await slow()).state === "active", "resumed"); await b.call(st, "downloads.do", { id, action: "cancel" }); await until(async () => (await slow()).state === "cancelled", "cancelled");
});
test("nothing went wrong behind the scenes", () => assert.equal(b.log(), ""));

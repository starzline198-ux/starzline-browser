// Ctrl+Shift+T: tabs and whole windows come back, newest first, after a restart too, and nothing private is ever kept.
import { test, before, after } from "node:test"; import assert from "node:assert/strict"; import { readFileSync, existsSync } from "node:fs"; import { join } from "node:path"; import { Browser, site, until, sleep } from "./harness.mjs";
let b, s; before(async () => { s = await site(); }); after(async () => { await b?.stop().catch(() => {}); b?.clean(); s.close(); });
const names = async () => (await b.tabs()).map(t => t.name), wins = () => b.ui("windows"), keys = k => b.ui("keys", { keys: k }), back = () => keys("ctrl+shift+t"), is = (l, what) => until(async () => JSON.stringify(await names()) === JSON.stringify(l), what).catch(async e => { throw new Error(e.message + " got " + JSON.stringify(await names()) + " in " + JSON.stringify(await wins())); });
const disk = () => ["session.json", "session.json.bak"].map(f => join(b.dir, f)).filter(existsSync).map(f => readFileSync(f, "utf8")).join("\n");

test("closed tabs come back one by one, each to its own place", async () => {
  b = await new Browser().start([s.url("/one")], { settings: { startup: "newtab" } }); b.open(s.url("/two"), s.url("/three"), s.url("/four")); await is(["Page one", "Page two", "Page three", "Page four"], "four tabs");
  await keys("ctrl+2"); await sleep(400); await keys("ctrl+w"); await is(["Page one", "Page three", "Page four"], "two closed"); await keys("ctrl+1"); await sleep(400); await keys("ctrl+w"); await is(["Page three", "Page four"], "one closed");
  await back(); await is(["Page one", "Page three", "Page four"], "one back"); await back(); await is(["Page one", "Page two", "Page three", "Page four"], "two back");
});
test("after a restart the whole window comes back, in place of the empty new tab, and only the front tab loads", async () => {
  await keys("ctrl+4"); await sleep(400); await keys("ctrl+w"); await is(["Page one", "Page two", "Page three"], "four closed"); await keys("ctrl+3"); await sleep(1800); await b.stop(); s.seen.length = 0; b = await new Browser(b.dir).start(); await is(["New tab"], "an empty start");
  await back(); await is(["Page one", "Page two", "Page three"], "the window back"); assert.equal((await wins()).length, 1); await b.page("/three"); await sleep(1000); assert.deepEqual([...new Set(s.seen.map(x => x.path))].filter(p => p !== "/favicon.ico"), ["/three"]);
  await back(); await is(["Page one", "Page two", "Page three", "Page four"], "the tab closed before that");
});
test("a window closed while another is open comes back as a window", async () => {
  await keys("ctrl+n"); await until(async () => (await wins()).length === 2, "a second window"); b.open(s.url("/five"), s.url("/six")); await until(async () => (await wins()).some(w => /Page six/.test(w)), "six in front"); await b.ui("close", { window: "Page six" }); await until(async () => (await wins()).length === 1, "closed");
  await back(); await until(async () => (await wins()).length === 2 && (await wins()).some(w => /Page six/.test(w)), "the window back"); await b.ui("close", { window: "Page six" }); await until(async () => (await wins()).length === 1, "closed again");
});
test("nothing from a private window is kept", async () => {
  b.private(s.url("/hush-hush")); await until(async () => (await wins()).some(w => /hush-hush/.test(w)), "private window"); await b.ui("close", { window: "Private" }); await until(async () => (await wins()).length === 1, "closed"); await sleep(2000); assert.ok(!disk().includes("hush-hush")); assert.ok(disk().includes("/six"), "the ordinary window is kept");
});
test("clearing history forgets closed tabs, on disk too", async () => {
  await b.click("Settings"); const p = await b.page("starzline://settings"); await b.call(p, "clear", { what: ["history"], hours: 0 }); const d = await until(() => { const d = JSON.parse(readFileSync(join(b.dir, "session.json"), "utf8")); return d.closed.length === 0 && d; }, "an empty list"); assert.ok(d); assert.ok(!disk().includes("/six"));
  const n = (await names()).length; await back(); await until(() => b.ui("has", { name: "Nothing was closed recently." }), "a word about it"); assert.equal((await names()).length, n);
});
test("nothing went wrong behind the scenes", () => assert.equal(b.log(), ""));

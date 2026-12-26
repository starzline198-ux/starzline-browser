import { test, before, after } from "node:test"; import assert from "node:assert/strict"; import { Browser, site, until, sleep } from "./harness.mjs";
let b, s; before(async () => { s = await site(); b = await new Browser().start([s.url("/quiet")], { settings: { memoryMode: "maximum", suspendMinutes: 1 } }); }); after(async () => { await b.stop().catch(() => {}); b.clean(); s.close(); });
test("background tabs freeze, then suspend, by themselves; audio and the current tab are left alone", async () => {
  await b.page("/quiet"); b.open(s.url("/sound")); const p = await b.page("/sound"); await p.click("#play"); await sleep(800); await b.click("Settings"); const set = await b.page("starzline://settings"), st = async h => (await b.call(set, "memory")).tabs.find(t => t.url.includes(h)).state;
  await until(async () => (await st("/quiet")) === "frozen", "freezing", 45000); assert.equal(await st("/sound"), "live"); await until(async () => (await st("/quiet")) === "suspended", "suspending", 75000); await sleep(1500); assert.equal(await st("/sound"), "live"); assert.equal(await st("starzline://settings"), "active");
});
test("nothing went wrong behind the scenes", () => assert.equal(b.log(), ""));

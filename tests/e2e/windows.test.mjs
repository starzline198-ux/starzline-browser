// Tabs can be pulled out into their own window and dropped into another, without loading again.
import { test, before, after } from "node:test"; import assert from "node:assert/strict"; import { Browser, site, sleep, until } from "./harness.mjs";
let b, s; const layout = () => b.ui("layout"), count = n => until(async () => { const l = await layout(); return l.length === n && l; }, n + " windows");
const mark = async p => p.evaluate(() => { window.kept = (window.kept ?? 0) + 1; document.querySelector("#t").value = "half a word"; }), kept = p => p.evaluate(() => window.kept === 1 && document.querySelector("#t").value === "half a word"), seen = p => p.evaluate(() => document.visibilityState === "visible");
const holds = (l, ...t) => l.find(w => t.every(n => w.tabs.includes("Page " + n)) && w.tabs.length === t.length);
before(async () => { s = await site(); b = await new Browser().start([s.url("/one")], { settings: { window: [40, 20, 900, 560, 0] } }); b.open(s.url("/two")); b.open(s.url("/three")); await b.page("/three"); await until(async () => (await b.tabs()).length === 3, "three tabs"); });
after(async () => { await b?.stop().catch(() => {}); b?.clean(); s.close(); });
test("pulling a tab down gives it a window of its own, with the page as it was", async () => {
  const p = await b.page("/two"); await mark(p); const [w] = await layout(), t = await b.ui("where", { name: "Page two" }), to = [t.x + 140, t.y + 330]; await b.ui("haul", { name: "Page two", path: to });
  const l = await count(2), own = holds(l, "two"); assert.ok(own, JSON.stringify(l)); assert.ok(holds(l, "one", "three"), JSON.stringify(l)); assert.ok(await kept(p), "loaded again"); await until(() => seen(p), "the page showing");
  const now = await b.ui("where", { name: "Page two" }); assert.ok(to[0] > now.x && to[0] < now.x + now.w && to[1] > now.y - 4 && to[1] < now.y + now.h + 4, "not under the pointer: " + JSON.stringify({ to, now })); assert.ok(Math.abs(own.w - w.w) < 6 && Math.abs(own.h - w.h) < 6, "another size: " + JSON.stringify({ own, w }));
});
test("the only tab moves its window", async () => {
  const from = (await layout()).find(w => w.tabs.includes("Page two")), t = await b.ui("where", { name: "Page two" }); await b.ui("haul", { name: "Page two", path: [t.x + 40 + 130, t.y + 24 + 60] }); const now = holds(await count(2), "two"); assert.ok(Math.abs(now.x - from.x - 130) < 4 && Math.abs(now.y - from.y - 60) < 4, JSON.stringify({ from, now }));
});
test("dropping it on the other window's tabs puts it back there", async () => {
  const p = await b.page("/two"), t = await b.ui("where", { name: "Page three" }); await b.ui("haul", { name: "Page two", path: [t.x + 60, t.y + 20] }); const l = await count(1); assert.equal(l[0].tabs.length, 3); assert.ok(await kept(p), "loaded again"); await until(() => seen(p), "the page showing"); await b.ui("keys", { keys: "ctrl+t" }); await until(async () => (await b.tabs()).length === 4, "still working"); await b.ui("keys", { keys: "ctrl+w" }); await until(async () => (await b.tabs()).length === 3, "three again");
});
test("out and back in without letting go changes nothing", async () => {
  const p = await b.page("/two"), t = await b.ui("where", { name: "Page two" }), o = await b.ui("where", { name: "Page one" }); await b.ui("haul", { name: "Page two", path: [t.x + 90, t.y + 260, o.x + 30, o.y + 20] }); const l = await count(1); assert.equal(l[0].tabs.length, 3); assert.equal(l[0].tabs[0], "Page two", l[0].tabs.join()); assert.ok(await kept(p), "loaded again");
});
test("a sleeping tab can be pulled out too, and wakes there", async () => {
  b.open("starzline://memory"); const m = await b.page("starzline://memory"); const one = (await b.call(m, "memory")).tabs.find(t => t.url.endsWith("/one")); await b.call(m, "memory.do", { action: "suspend", id: one.id }); await until(async () => (await b.tabs()).find(t => t.name === "Page one").state === "Suspended", "asleep");
  const t = await b.ui("where", { name: "Page one" }); await b.ui("haul", { name: "Page one", path: [t.x + 90, t.y + 300] }); await count(2); const p = await b.page("/one"); await until(() => seen(p), "awake"); await b.ui("close", { window: "Page one" }); await count(1);
});
test("the tab menu can do it as well", async () => {
  await b.ui("right", { name: "Page three" }); await until(() => b.ui("has", { name: "Move to new window" }), "the menu"); await b.click("Move to new window"); const l = await count(2); assert.ok(holds(l, "three"), JSON.stringify(l)); await b.ui("close", { window: "Page three" }); await count(1);
});
test("a private tab never joins an ordinary window", async () => {
  b.private(s.url("/secret")); await b.page("/secret"); await count(2); const t = await b.ui("where", { name: "Page two" }); await b.ui("haul", { name: "Page secret", path: [t.x + 60, t.y + 20] }); await sleep(400); const l = await count(2); assert.ok(l.find(w => /Private/.test(w.name)).tabs.includes("Page secret")); assert.ok(!l.find(w => !/Private/.test(w.name)).tabs.includes("Page secret"));
  assert.doesNotMatch(b.log(), /Unhandled|Moving a tab/);
});

// Tabs down the side: they're beside the page and not over it, they can be slimmed to icons, sorted by dragging, pulled out, and put back on top.
import { test, before, after } from "node:test"; import assert from "node:assert/strict"; import { Browser, site, sleep, until } from "./harness.mjs";
let b, s; const names = async () => (await b.tabs()).map(t => t.name.replace("Page ", "")).join(), row = w => until(async () => (await names()) === w && true, "the tabs " + w).catch(async e => { throw new Error(e.message + ", got " + await names()); });
const at = n => b.ui("where", { name: n }), has = n => until(() => b.ui("has", { name: n }), n);
before(async () => { s = await site(); b = await new Browser().start([s.url("/one")], { settings: { window: [40, 20, 1100, 560, 0], tabPlace: "side" } }); for (const n of ["two", "three", "four"]) { b.open(s.url("/" + n)); await b.page("/" + n); } await row("one,two,three,four"); });
after(async () => { await b?.stop().catch(() => {}); b?.clean(); s.close(); });
test("the tabs are in a column, one under the other, and the page starts beside them", async () => {
  const [one, two] = [await at("Page one"), await at("Page two")]; assert.ok(Math.abs(one.x - two.x) < 2 && two.y >= one.y + one.h - 1 && one.w > 180, JSON.stringify({ one, two }));
  const wide = await (await b.page("/four")).evaluate(() => innerWidth), win = (await b.ui("layout"))[0]; assert.ok(wide < win.w && win.w - wide > 180, `the page is ${wide} wide in a window of ${win.w}`);
});
test("only icons gives the page more room, and names come back", async () => {
  const p = await b.page("/four"), before = await p.evaluate(() => innerWidth); await b.click("Show only icons"); await until(async () => (await p.evaluate(() => innerWidth)) > before + 100, "a wider page"); assert.ok((await at("Page two")).w < 90); await row("one,two,three,four"); await b.click("Show tab names"); await until(async () => (await p.evaluate(() => innerWidth)) === before, "the page to go back");
});
test("clicking, closing and dragging work in the column", async () => {
  await b.click("Page two"); await until(async () => (await b.tabs()).find(t => t.on)?.name === "Page two", "two in front"); const one = await at("Page one"), two = await at("Page two");
  await b.ui("haul", { name: "Page two", path: [two.x + 40, one.y + 6] }); await row("two,one,three,four"); await b.ui("keys", { keys: "ctrl+w" }); await row("one,three,four"); await b.ui("keys", { keys: "ctrl+shift+t" }); await row("two,one,three,four");
});
test("a tab pulled out sideways gets its own window", async () => {
  const t = await at("Page three"), k = t.h / 34; await b.ui("haul", { name: "Page three", path: [t.x + 330 * k, t.y + 60, t.x + 420 * k, t.y + 90].map(Math.round) }); const l = await until(async () => { const l = await b.ui("layout"); return l.length === 2 && l; }, "two windows"); assert.deepEqual(l.map(w => w.tabs.join()).sort(), ["Page three", "Page two,Page one,Page four"].sort()); await b.ui("close", { window: "Page three" }); await until(async () => (await b.ui("layout")).length === 1, "one window");
});
test("a maximized window is the same again after full screen", async () => {
  const size = async () => { const { x, y, w, h } = (await b.ui("layout"))[0]; return [x, y, w, h].join(); }, first = await size(); await b.click("Maximize"); await until(() => b.ui("has", { name: "Restore" }), "the restore button"); const big = await until(async () => { const s = await size(); return s !== first && s; }, "it to be maximized");
  await b.ui("keys", { keys: "f11" }); await until(async () => await size() !== big, "full screen"); await b.ui("keys", { keys: "f11" }); await until(async () => await size() === big, "the same size as before"); await b.click("Restore"); await until(async () => await size() === first, "the window again");
});
test("a page can still fill the screen, and the tabs can go back on top", async () => {
  const win = (await b.ui("layout"))[0]; await b.ui("keys", { keys: "f11" }); await until(async () => (await b.ui("layout"))[0].w > win.w, "full screen"); await b.ui("keys", { keys: "f11" }); await until(async () => (await b.ui("layout"))[0].w === win.w, "the window again");
  await b.ui("right", { name: "Page one" }); await b.click("Show tabs across the top"); const one = await until(async () => { const [x, y] = [await at("Page two"), await at("Page one")]; return Math.abs(x.y - y.y) < 2 && x; }, "a row"); assert.ok(one); assert.doesNotMatch(b.log(), /Unhandled/);
});

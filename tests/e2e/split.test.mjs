// Split view: two pages at once, each saying which site it is, with the address bar and sites' questions about the one in use.
import { test, before, after } from "node:test"; import assert from "node:assert/strict"; import { Browser, site, sleep, until } from "./harness.mjs";
let b, s; const has = n => until(() => b.ui("has", { name: n }), n), front = async () => (await b.tabs()).find(t => t.on)?.name, inFront = n => until(async () => (await front()) === n, n + " in front"), wide = async p => (await b.page(p)).evaluate(() => innerWidth), 
  // the debugging connection makes every page say it's visible, so ask Windows which pages are really on the screen
  pages = async () => (await b.ui("pages")).length, both = () => until(async () => (await pages()) === 2, "two pages on the screen"), single = () => until(async () => (await pages()) === 1, "one page on the screen");
const address = () => b.ui("value", { name: "Address and search bar" });
before(async () => { s = await site(); b = await new Browser().start([s.url("/one")], { settings: { window: [40, 20, 1200, 600, 0] } }); for (const n of ["two", "three"]) { b.open(s.url("/" + n)); await b.page("/" + n); } await inFront("Page three"); });
after(async () => { await b?.stop().catch(() => {}); b?.clean(); s.close(); });
test("two tabs are shown at once, each half as wide, and both stay awake", async () => {
  const all = await wide("/three"); await b.ui("right", { name: "Page one" }); await b.click("Show beside the open tab"); await has("127.0.0.1, left page"); await has("127.0.0.1, right page");
  await both(); const [l, r] = [await wide("/three"), await wide("/one")]; assert.ok(Math.abs(l - r) < 4 && l + r < all && l + r > all - 20, JSON.stringify({ all, l, r })); assert.equal(await front(), "Page three");
});
test("the half that's clicked is the one the address bar is about", async () => {
  assert.match(await address(), /\/three$/); await b.click("127.0.0.1, right page"); await inFront("Page one"); assert.match(await address(), /\/one$/); await both(); await b.click("127.0.0.1, left page"); await inFront("Page three"); assert.match(await address(), /\/three$/); await both();
});
test("the page in the other half can't take the keyboard for itself", async () => {
  await (await b.page("/one")).evaluate(() => { window.focus(); document.querySelector("#t").focus(); setInterval(() => { window.focus(); document.querySelector("#t").focus(); }, 100); }); await sleep(900); assert.equal(await front(), "Page three"); assert.match(await address(), /\/three$/);
});
test("a question from the other half waits until that half is in front", async () => {
  await (await b.page("/one")).evaluate(() => { navigator.geolocation.getCurrentPosition(() => {}, () => {}); }); await has("127.0.0.1, right page, wants to ask you something"); assert.ok(!(await b.ui("has", { name: "Allow" })), "nothing is asked under the wrong address"); await b.click("127.0.0.1, right page, wants to ask you something"); await has("Allow"); assert.match(await address(), /\/one$/); await b.click("Block"); await b.click("127.0.0.1, left page"); await inFront("Page three");
});
test("the gap can be dragged", async () => { const g = await b.ui("where", { name: "Drag to give one page more room" }), before = await wide("/three"); await b.ui("haul", { name: "Drag to give one page more room", from: 3, path: [g.x + 160, g.y + 60, g.x + 303, g.y + 60] }); await until(async () => (await wide("/three")) > before + 120, "the left page to get wider"); });
test("another tab takes the whole window, and coming back shows both again", async () => {
  await b.click("Page two"); await single(); assert.match(await address(), /\/two$/); await b.click("Page one"); await both(); assert.match(await address(), /\/one$/);
});
test("it is still there after a restart", async () => {
  await b.click("Menu"); await b.click("Exit"); await b.exited; b.ps?.stdin.end(); b = await new Browser(b.dir).start([]); await has("127.0.0.1, left page"); await both(); await b.page("/one"); await b.page("/three");
});
test("closing one half gives the other the window, and ending it keeps both tabs", async () => {
  await b.ui("keys", { keys: "alt+shift+n" }); await single(); assert.equal((await b.tabs()).length, 3); const one = await front(); await b.ui("keys", { keys: "alt+shift+n" }); await has("New tab, right page"); await inFront("New tab"); await b.ui("keys", { keys: "ctrl+w" }); await inFront(one); assert.ok(!(await b.ui("has", { name: "127.0.0.1, left page" }))); assert.doesNotMatch(b.log(), /Unhandled/);
});

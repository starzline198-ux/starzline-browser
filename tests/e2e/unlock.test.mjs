import { test } from "node:test"; import assert from "node:assert/strict"; import { readFileSync } from "node:fs"; import { join } from "node:path"; import { Browser, site, until, sleep } from "./harness.mjs";

/** Tries to select a line of text and to right-click it, and says what the page noticed. Nothing is put on the clipboard. */
async function attempt(p, f = p) {
  await f.evaluate(() => { got.length = 0; getSelection().removeAllRanges(); }); const box = await f.locator("#words").boundingBox(), x = box.x + 60, y = box.y + box.height / 2;
  await p.mouse.click(x, y, { clickCount: 3 }); const picked = await f.evaluate(() => getSelection().toString().trim()); await p.keyboard.press("Control+a"); await p.keyboard.press("j"); const all = await f.evaluate(() => getSelection().toString().includes("anyone")); await p.mouse.click(x, y, { button: "right" }); await sleep(200); await p.keyboard.press("Escape"); return { picked, all, got: await f.evaluate(() => got) };
}
const saved = b => JSON.parse(readFileSync(join(b.dir, "settings.json"), "utf8")).copySites ?? [];
test("a site that blocks copying and right-clicking can't, once it's told not to", async () => {
  const s = await site(), b = await new Browser().start([s.url("/locked")]); try {
    const p = await b.page("/locked"); await p.waitForSelector("#words"); await sleep(500); let r = await attempt(p); assert.equal(r.picked, "", "blocked to begin with"); assert.ok(r.got.includes("contextmenu") && r.got.includes("keydowna"), "the page sees everything to begin with: " + r.got);
    await b.click("Locked").catch(() => {}); await b.ui("right", { name: "Locked" }); await b.click("Always allow copy and right-click"); await until(async () => (await attempt(p)).picked.startsWith("These words"), "selecting to work, without loading the page again", 8000);
    r = await attempt(p); assert.ok(r.all, "Ctrl+A"); assert.ok(!r.got.includes("contextmenu") && !r.got.includes("selectstart") && !r.got.includes("keydowna"), "the page isn't asked: " + r.got); assert.ok(r.got.includes("keydownj"), "ordinary keys still reach it: " + r.got);
    await p.locator("#b").click(); assert.deepEqual(await p.evaluate(() => [window.pressed, window.held, typeof __szFree]), [1, 1, "undefined"], "buttons work, and nothing of ours can be seen"); await until(() => saved(b).join() === s.host, "the choice to be saved");
    await p.reload(); await p.waitForSelector("#words"); r = await attempt(p); assert.ok(r.picked.startsWith("These words"), "still so after loading again"); assert.ok(!r.got.includes("contextmenu")); const f = p.frames().find(f => f.url().includes("?in")); r = await attempt(p, f); assert.ok(r.picked.startsWith("These words"), "and in a page inside it"); assert.ok(!r.got.includes("contextmenu"));
    b.open(s.url("/locked").replace("127.0.0.1", "localhost")); const q = await b.page("localhost"); await q.waitForSelector("#words"); await sleep(500); assert.equal((await attempt(q)).picked, "", "other sites are left alone");
    await b.click("Locked").catch(() => {}); await until(async () => (await b.tabs())[0].on, "the first tab", 4000).catch(() => {}); await p.bringToFront(); b.open(s.url("/locked?again")); const a = await b.page("/locked?again"); await a.waitForSelector("#words"); await sleep(600); await b.ui("click", { name: "Site information" }).catch(() => {}); if (!(await b.ui("has", { name: "Undo" }))) await b.ui("click", { id: "site" }); await b.click("Undo"); await until(() => saved(b).length === 0, "it to be forgotten"); await until(async () => (await attempt(a)).picked === "", "the site to decide again"); assert.equal(b.log(), "");
  } finally { await b.stop().catch(() => {}); b.clean(); s.close(); }
});
test("a private window's choice isn't written down", async () => {
  const s = await site(), b = await new Browser().start([s.url("/one")]); try {
    await b.page("/one"); b.private(s.url("/locked")); const p = await b.page("/locked"); await p.waitForSelector("#words"); await sleep(800); await b.ui("right", { name: "Locked" }); await b.click("Always allow copy and right-click"); await until(async () => (await attempt(p)).picked.startsWith("These words"), "selecting to work", 8000); await sleep(1500); assert.ok(!readFileSync(join(b.dir, "settings.json"), "utf8").includes(s.host)); assert.equal(b.log(), "");
  } finally { await b.stop().catch(() => {}); b.clean(); s.close(); }
});

import { test } from "node:test"; import assert from "node:assert/strict"; import { readFileSync } from "node:fs"; import { join } from "node:path"; import jsqr from "jsqr"; import { Browser, site, until, sleep } from "./harness.mjs";

/** What a phone's camera would read from a picture of the window. */
async function read(b, page, name) {
  const file = join(b.dir, name + ".png"); await b.shot(file); const url = "data:image/png;base64," + readFileSync(file).toString("base64");
  const p = await page.evaluate(async u => { const i = await createImageBitmap(await (await fetch(u)).blob()), c = new OffscreenCanvas(i.width, i.height).getContext("2d"); c.drawImage(i, 0, 0); const d = c.getImageData(0, 0, i.width, i.height).data; let s = ""; for (let n = 0; n < d.length; n += 32768) s += String.fromCharCode(...d.subarray(n, n + 32768)); return { w: i.width, h: i.height, d: btoa(s) }; }, url);
  return jsqr(new Uint8ClampedArray(Buffer.from(p.d, "base64")), p.w, p.h)?.data;
}
test("a page's address becomes a code a phone can read, short or long", async () => {
  const s = await site(), b = await new Browser().start([s.url("/shop?q=desk%20lamp&page=2")]); try {
    let p = await b.page("/shop"); await b.click("Menu"); await b.click("Send to your phone"); await until(() => b.ui("has", { name: "Open on your phone" }), "the panel"); await sleep(500);
    assert.equal(await read(b, p, "short"), s.url("/shop?q=desk%20lamp&page=2")); assert.ok(await b.ui("has", { name: "This address only works on this PC, so a phone won't be able to open it." }));
    await b.ui("keys", { keys: "esc" }); const long = s.url("/two?" + "abcdefghij".repeat(84)); b.open(long); p = await b.page("/two?abc"); await sleep(600); await b.click("Menu"); await b.click("Send to your phone"); await until(() => b.ui("has", { name: "Open on your phone" }), "the panel again"); await sleep(500); assert.equal(await read(b, p, "long"), long);
    await b.ui("keys", { keys: "esc" }); b.open(s.url("/three?" + "x".repeat(1200))); await b.page("/three?"); await sleep(600); await b.click("Menu"); await b.click("Send to your phone"); await until(() => b.ui("has", { name: "This address is too long for a QR code. Copy it instead." }), "the message"); assert.equal(b.log(), "");
  } finally { await b.stop().catch(() => {}); b.clean(); s.close(); }
});
test("our own pages have no address to send", async () => { const b = await new Browser().start([]); try { await b.page("starzline://newtab"); await b.click("Menu"); await until(() => b.ui("has", { name: "Send to your phone" }), "the menu"); assert.equal(await b.ui("enabled", { name: "Send to your phone" }), false); await b.ui("keys", { keys: "esc" }); } finally { await b.stop().catch(() => {}); b.clean(); } });

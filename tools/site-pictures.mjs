// Retakes the site's pictures of Starzline from the built program, out of sight. node tools/site-pictures.mjs <folder> [which,ones], then look at them before putting them in site/img.
// The Chrome and Brave pictures are taken by hand, and so is the picture people see when the site is shared.
import { copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs"; import { createServer } from "node:http"; import { tmpdir } from "node:os"; import { dirname, join, resolve } from "node:path";
import { Browser, EXE, sleep, until } from "../tests/e2e/harness.mjs"; import { half, make, note } from "./update.mjs";
const out = resolve(process.argv[2] ?? "out/site"), LAKE = "lake", box = mkdtempSync(join(tmpdir(), "starzline-pictures-")), next = "1.1.1", only = process.argv[3]?.split(","); mkdirSync(out, { recursive: true });
const pages = ["https://www.python.org/", "https://rust-lang.org/", "https://developer.mozilla.org/en-US/", "https://en.wikipedia.org/wiki/Lighthouse"];
async function run(w, h, settings, f, exe) { const b = new Browser(); if (exe) b.exe = exe; try { await b.start([], { settings: { theme: "dark", shortcuts: undefined, window: [60, 20, w, h, 0], ...settings } }); await f(b, n => b.shot(join(out, n + ".png"))); } catch (e) { console.log("ERR", e.message); process.exitCode = 1; } const l = b.log(); if (l) console.log(l); await b.stop().catch(e => console.log(e.message)); b.clean(); }
const look = async (b, u) => { const p = await b.page(u); await p.waitForLoadState("load", { timeout: 25000 }).catch(() => {}); return p; };
const jobs = {
  newtab: () => run(1240, 720, { background: LAKE }, async (b, snap) => { await b.page("starzline://newtab"); await sleep(2500); await snap("newtab-dark"); }),
  looks: () => run(1080, 640, { background: "dunes" }, async (b, snap) => { const p = await b.page("starzline://newtab"); await sleep(2000); await p.getByRole("button", { name: /customi/i }).first().click(); await sleep(1500); await snap("looks"); }),
  side: () => run(1080, 640, {}, async (b, snap) => { const [first, ...rest] = pages; await b.go(first); await look(b, "python.org"); for (const u of rest) { b.open(u); await look(b, new URL(u).host.replace("www.", "")); } await sleep(4000); await snap("side-starzline"); }),
  memory: () => run(1080, 640, {}, async (b, snap) => { for (const u of [pages[3], pages[1], pages[0], pages[2], "https://www.nasa.gov/"]) { b.open(u); await look(b, new URL(u).host.replace("www.", "")); } b.open("starzline://memory/"); const m = await b.page("starzline://memory"); await sleep(9000); await m.getByRole("button", { name: /suspend background/i }).click(); await sleep(7000); await snap("memory"); }),
  // a copy that trusts a throwaway key is offered a made-up version, so the bar in the picture is the real one
  update: async () => {
    const key = make(), exe = join(box, "app", "Starzline.exe"); mkdirSync(dirname(exe)); const code = readFileSync(EXE), real = readFileSync(new URL("../src/rust/update-key.pub", import.meta.url)); half(key).copy(code, code.indexOf(real)); writeFileSync(exe, code); copyFileSync(join(dirname(EXE), "WebView2Loader.dll"), join(box, "app/WebView2Loader.dll")); if (existsSync(join(dirname(EXE), "shield"))) cpSync(join(dirname(EXE), "shield"), join(box, "app/shield"), { recursive: true }); writeFileSync(join(box, "app/unins000.exe"), "");
    const web = createServer((q, r) => r.end(note(key, next, Buffer.from("not a real setup file")))); await new Promise(r => web.listen(0, "127.0.0.1", r)); process.env.STARZLINE_UPDATES = `http://127.0.0.1:${web.address().port}/`;
    await run(1080, 640, { background: LAKE }, async (b, snap) => { await until(() => b.ui("has", { name: "Update" }), "the update bar", 15000); await sleep(2000); await snap("update"); }, exe); web.close();
  },
};
const want = n => !only || only.includes(n), { update, ...rest } = jobs; await Promise.all(Object.entries(rest).filter(([n]) => want(n)).map(([, f]) => f())); if (want("update")) await update(); rmSync(box, { recursive: true, force: true, maxRetries: 8, retryDelay: 250 }); process.exit();

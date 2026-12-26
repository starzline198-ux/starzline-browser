// Two versions of Starzline on one profile: the second asks which to use. STARZLINE_OTHER picks the version that's open first.
import { test, before, after } from "node:test"; import assert from "node:assert/strict"; import { cpSync, mkdtempSync, readFileSync, rmSync, existsSync } from "node:fs"; import { createInterface } from "node:readline"; import { tmpdir } from "node:os"; import { dirname, join } from "node:path"; import { fileURLToPath } from "node:url"; import { Browser, EXE, hidden, site, until, sleep } from "./harness.mjs";
let s, b, copy; const helpers = [];
before(async () => { s = await site(); copy = mkdtempSync(join(tmpdir(), "starzline-other-")); for (const f of ["Starzline.exe", "WebView2Loader.dll", "shield"]) cpSync(join(dirname(EXE), f), join(copy, f), { recursive: true }); });
after(async () => { for (const h of helpers) h.stdin.end(); await b?.stop().catch(() => {}); b?.clean(); s.close(); rmSync(copy, { recursive: true, force: true, maxRetries: 8, retryDelay: 250 }); });
/** Starts the version being tested while the other is open, and gives a way to read and answer its question. */
async function second(url) {
  const file = join(b.dir, "second" + helpers.length), port = 9950 + helpers.length + process.pid % 40; const proc = hidden(file, EXE, ["--data-dir=" + b.dir, url], { env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=" + port }, stdio: "ignore" }); const gone = new Promise(r => proc.on("exit", r)); await until(() => existsSync(file) && +readFileSync(file, "utf8"), "the second copy"); const pid = +readFileSync(file, "utf8");
  const ps = hidden(file + "ps", "powershell.exe", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", join(dirname(fileURLToPath(import.meta.url)), "uia.ps1"), "-ProcessId", String(pid)], { stdio: ["pipe", "pipe", "ignore"] }); helpers.push(ps); const wait = []; createInterface({ input: ps.stdout }).on("line", l => wait.shift()?.(JSON.parse(l)));
  const ui = (cmd, args = {}) => new Promise((ok, no) => { wait.push(r => r.ok ? ok(r.v) : no(new Error(r.error))); ps.stdin.write(JSON.stringify({ do: cmd, ...args }) + "\n"); }); return { pid, proc, gone, ui, box: () => until(() => ui("box"), "a question", 15000) };
}
const names = async ui => (await ui("tabs")).map(t => t.name);
test("saying no keeps the open one, which gets the link", async () => {
  b = new Browser(); b.exe = process.env.STARZLINE_OTHER ?? join(copy, "Starzline.exe"); await b.start([s.url("/one"), "starzline://settings"]); await b.page("/one"); const n = await second(s.url("/two")); assert.match(await n.box(), /Another version of Starzline is already open/); await n.ui("answer", { button: 7 }); await n.gone; await until(() => s.seen.some(x => x.path === "/two"), "the link in the open one"); assert.equal(b.proc.exitCode, null);
});
test("with two windows open nothing is closed", async () => {
  await b.ui("keys", { keys: "ctrl+n" }); await until(async () => (await b.ui("windows")).length === 2, "a second window"); const n = await second(s.url("/three")); assert.match(await n.box(), /more than one window/); await n.ui("answer", { button: 2 }); await n.gone; assert.equal((await b.ui("windows")).length, 2); assert.ok(!s.seen.some(x => x.path === "/three")); await b.ui("close"); await until(async () => (await b.ui("windows")).length === 1, "one window");
});
test("saying yes closes it and carries on with its tabs", async () => {
  const before = await b.tabs(); const n = await second(s.url("/four")); await n.box(); await b.pw.close(); await n.ui("answer", { button: 6 }); await b.exited; await until(() => s.seen.some(x => x.path === "/four"), "the link in the new one", 25000); const now = await names(n.ui); for (const t of before) if (!/New tab/.test(t.name)) assert.ok(now.includes(t.name), t.name + " is missing from " + now);
  b.pid = n.pid; b.proc = n.proc; b.exited = n.gone; b.ps.stdin.end(); b.ps = helpers.at(-1); b.ui = (c, a) => n.ui(c, a); b.pw = null; await b.stop(); await sleep(300);
});
test("the same version just gets the link, with no question", async () => { b = new Browser(b.dir); await b.start([s.url("/five")]); await b.page("/five"); b.open(s.url("/six")); await until(() => s.seen.some(x => x.path === "/six"), "the link"); assert.equal(b.log().trim(), ""); });

// Starzline Files making, renaming, deleting, copying and moving things, on made-up folders only.
import test, { before, beforeEach, after } from "node:test"; import assert from "node:assert/strict"; import { existsSync, readdirSync, readFileSync, writeFileSync, mkdirSync } from "node:fs"; import { join } from "node:path"; import { Files, fill } from "./files-app.mjs"; import { sleep, until } from "./harness.mjs";
let f; const at = n => join(f.root, n), is = n => existsSync(at(n)), O = { timeout: 45000 };
before(async () => { f = new Files(); fill(f.root); await f.start(); await f.sees("notes.txt"); }, O); /** Each test starts with one tab on the made-up folder, whatever the last one left behind. */
beforeEach(async () => { await f.keys("esc"); for (let n = (await f.ui("tabs")).length; n > 1; n--) await f.keys("ctrl+w"); await f.go(f.root); await f.sees("notes.txt"); }, O); after(async () => { await f.stop(); const l = f.log(); f.clean(); assert.doesNotMatch(l, /Unhandled/, "it closed cleanly"); });

test("makes, names, deletes and brings back a folder", O, async () => {
  await f.click("New folder"); await until(() => is("New folder"), "the folder"); await sleep(500); await f.ui("set", { name: "New name", text: "Plans" }); await f.keys("enter"); await until(() => is("Plans") && !is("New folder"), "the new name"); await f.sees("Plans");
  await f.pick("Plans"); await f.keys("del"); await until(() => !is("Plans"), "it to go"); await f.gone("Plans"); await f.keys("ctrl+z"); await until(() => is("Plans"), "it back from the Recycle Bin");
});
test("copies, cuts and pastes, and undoes each", O, async () => {
  await f.pick("notes.txt"); await f.keys("ctrl+c"); await f.keys("ctrl+v"); await until(() => readdirSync(f.root).filter(n => n.startsWith("notes")).length === 2, "a second copy"); await sleep(400); await f.keys("ctrl+z"); await until(() => readdirSync(f.root).filter(n => n.startsWith("notes")).length === 1, "the copy to go"); assert.equal(readFileSync(at("notes.txt"), "utf8"), "one");
  await f.pick("notes.txt"); await f.keys("ctrl+x"); await f.go(at("Plans")); await f.sees("This folder is empty"); await f.keys("ctrl+v"); await until(() => is("Plans/notes.txt") && !is("notes.txt"), "the move"); await f.sees("notes.txt"); await sleep(400); await f.keys("ctrl+z"); await until(() => is("notes.txt") && !is("Plans/notes.txt"), "it back"); await f.go(f.root); await f.sees("notes.txt");
});
test("renames with F2, keeping the ending, and refuses bad names", O, async () => {
  await f.pick("page 2.txt"); await f.keys("f2"); await sleep(300); await f.ui("set", { name: "New name", text: "what?.txt" }); await f.keys("enter"); await until(async () => (await f.ui("names")).some(n => n.startsWith("A name can't have")), "why not"); assert.ok(is("page 2.txt")); await f.pick("page 2.txt"); await f.keys("f2"); await sleep(300); await f.ui("set", { name: "New name", text: "page two.txt" }); await f.keys("enter"); await until(() => is("page two.txt"), "the name"); await sleep(400); await f.keys("ctrl+z"); await until(() => is("page 2.txt"), "the old name");
});
test("nothing went wrong on the way", O, async () => { assert.doesNotMatch(f.log(), /Unhandled|panick|Refused|already borrowed|Restoring/); });
test("asks before replacing, and never closes in the middle of a job", O, async () => {
  const g = new Files(); fill(g.root); writeFileSync(join(g.root, "Invoices/notes.txt"), "older"); await g.start(); await g.pick("notes.txt"); await g.keys("ctrl+c"); await g.go(join(g.root, "Invoices")); await g.sees("invoice march.pdf"); await g.keys("ctrl+v"); await until(() => g.ui("asked"), "Windows to ask"); assert.equal(readFileSync(join(g.root, "Invoices/notes.txt"), "utf8"), "older");
  await g.ui("close"); await until(async () => (await g.ui("names")).some(n => n.startsWith("Still working")), "it to say so"); await sleep(1500); assert.equal(g.proc.exitCode, null, "still open"); await g.ui("dismiss"); await Promise.race([g.exited, sleep(8000).then(() => { throw new Error("it didn't close afterwards"); })]); assert.equal(readFileSync(join(g.root, "Invoices/notes.txt"), "utf8"), "older"); assert.doesNotMatch(g.log(), /Unhandled/); g.ps.stdin.end(); g.clean();
});

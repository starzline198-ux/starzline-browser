// Starzline Files, used the way a person would, on made-up folders only.
import test, { before, beforeEach, after } from "node:test"; import assert from "node:assert/strict"; import { existsSync, readdirSync, readFileSync, writeFileSync, mkdirSync } from "node:fs"; import { join } from "node:path"; import { Files, fill } from "./files-app.mjs"; import { sleep, until } from "./harness.mjs";
let f; const at = n => join(f.root, n), is = n => existsSync(at(n)), O = { timeout: 45000 };
before(async () => { f = new Files(); fill(f.root); await f.start(); await f.sees("notes.txt"); }, O); /** Each test starts with one tab on the made-up folder, whatever the last one left behind. */
beforeEach(async () => { await f.keys("esc"); for (let n = (await f.ui("tabs")).length; n > 1; n--) await f.keys("ctrl+w"); await f.go(f.root); await f.sees("notes.txt"); }, O); after(async () => { await f.stop(); const l = f.log(); f.clean(); assert.doesNotMatch(l, /Unhandled/, "it closed cleanly"); });

test("lists a folder in Windows' order and says how much is in it", O, async () => {
  const n = await f.ui("names"), at = x => n.indexOf(x); assert.ok(at("Holiday 2025") < at("beach.png")); assert.ok(at("page 2.txt") > 0 && at("page 2.txt") < at("page 10.txt")); assert.ok(n.includes("15 items")); assert.deepEqual(await f.ui("windows"), ["stuff - Starzline Files"]);
});
test("goes into folders, back, up and by address", O, async () => {
  await f.pick("School"); await f.keys("enter"); await f.sees("History"); await f.keys("alt+left"); await f.sees("notes.txt"); await f.click("Forward"); await f.sees("History"); await f.click("Up"); await f.sees("notes.txt");
  await f.go(at("School/History/Old essays")); await f.sees("essay march.txt"); await f.click("Go to School"); await f.sees("History"); await f.go(at("nowhere")); await until(async () => (await f.ui("names")).some(n => n.startsWith("There's no folder at")), "a message"); await f.go(f.root); await f.sees("notes.txt");
});
test("tabs open, switch, close and come back", O, async () => {
  await f.keys("ctrl+t"); await until(async () => (await f.ui("tabs")).length === 2, "two tabs"); await f.sees("Drives"); await f.open(at("Invoices")); await until(async () => (await f.ui("tabs")).length === 3, "a third"); await f.sees("invoice march.pdf"); assert.equal((await f.ui("windows")).length, 1);
  await f.keys("ctrl+w"); await f.keys("ctrl+w"); await until(async () => (await f.ui("tabs")).length === 1, "one tab"); await f.sees("notes.txt"); await f.keys("ctrl+shift+t"); await until(async () => (await f.ui("tabs")).length === 2, "it back"); await f.keys("ctrl+w"); await f.sees("notes.txt");
});
test("finds files in folders inside", O, async () => {
  await f.ui("set", { name: "Search", text: "march" }); await f.sees("invoice march.pdf"); await f.sees("essay march.txt"); assert.equal(await f.has("notes.txt"), false); await until(async () => (await f.ui("names")).includes("2 items found"), "the count"); await f.keys("esc"); await f.sees("notes.txt");
});
test("notices changes made by other programs", O, async () => { writeFileSync(at("from outside.txt"), "x"); await f.sees("from outside.txt", 4000); const { rmSync } = await import("node:fs"); rmSync(at("from outside.txt")); await f.gone("from outside.txt"); });
test("menus, views and sorting", O, async () => {
  await f.pick("notes.txt"); await f.keys("menu"); await f.sees("Properties"); for (const n of ["Open", "Cut", "Copy", "Rename", "Delete"]) assert.ok(await f.has(n), n); assert.ok((await f.ui("names")).includes("More options…")); await f.keys("esc"); await f.click("Show as pictures"); await f.sees("Show as a list"); await f.sees("beach.png"); await f.click("Show as a list"); await f.sees("Show as pictures");
  await f.click("Sort by size"); await sleep(400); let n = await f.ui("names"); assert.ok(n.indexOf("Song demo.mp3") < n.indexOf("notes.txt")); await f.click("Sort by name"); await sleep(400); n = await f.ui("names"); assert.ok(n.indexOf("beach.png") < n.indexOf("Song demo.mp3"));
});
test("a big folder opens quickly and scrolls to the end", O, async () => {
  mkdirSync(at("Big")); for (let i = 0; i < 6000; i++) writeFileSync(at(`Big/file ${i}.txt`), ""); await f.go(at("Big")); await until(async () => (await f.ui("names")).includes("6,000 items"), "all of them"); await f.keys("end"); await f.sees("file 5999.txt"); await f.keys("ctrl+a"); await until(async () => (await f.ui("names")).some(n => n.includes("6,000 picked")), "all picked"); await f.go(f.root); await f.sees("notes.txt");
});
test("the pointer is a finger over things that take one click, and an arrow over files", O, async () => {
  await f.go(f.root); await f.sees("notes.txt"); const over = name => f.ui("pointer", { name });
  for (const n of ["New tab", "Home", "Recycle Bin", "Sort by name"]) assert.equal(await over(n), "finger", n);
  for (const n of ["notes.txt", "Invoices", "Close"]) assert.equal(await over(n), "arrow", n);
});
test("opening a file is left to Windows, and nothing went wrong on the way", O, async () => { await f.pick("notes.txt"); await f.keys("enter"); await until(() => f.log().includes("open " + at("notes.txt")), "the request"); assert.doesNotMatch(f.log(), /Unhandled|panick|Refused|already borrowed/); });

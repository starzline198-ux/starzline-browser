// Runs the real StarzlineFiles.exe on a folder made up for the test. --only-in makes the program itself refuse to change anything outside it.
import { Browser, hidden, until, sleep } from "./harness.mjs";
import { readFileSync, writeFileSync, mkdirSync, mkdtempSync, existsSync, rmSync } from "node:fs";
import { createInterface } from "node:readline"; import { tmpdir } from "node:os"; import { join, dirname } from "node:path"; import { fileURLToPath } from "node:url"; import { deflateSync, crc32 } from "node:zlib";
const here = dirname(fileURLToPath(import.meta.url)); export const FILES = process.env.STARZLINE_FILES ?? join(here, "../../src/rust/target/release/StarzlineFiles.exe");

/** A small picture with a smooth slope of colour. */
export function picture(w, h, [r, g, b]) { const part = (t, d) => { const x = Buffer.concat([Buffer.from(t), d]), o = Buffer.alloc(x.length + 8); o.writeUInt32BE(d.length); x.copy(o, 4); o.writeUInt32BE(crc32(x), x.length + 4); return o; }, head = Buffer.alloc(13); head.writeUInt32BE(w); head.writeUInt32BE(h, 4); head[8] = 8; head[9] = 2; const rows = Buffer.alloc(h * (1 + w * 3)); for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const o = y * (1 + w * 3) + 1 + x * 3, k = .35 + .65 * (x / w * .5 + (1 - y / h) * .5); rows[o] = r * k; rows[o + 1] = g * k; rows[o + 2] = b * k; } return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), part("IHDR", head), part("IDAT", deflateSync(rows)), part("IEND", Buffer.alloc(0))]); }
/** Something like a real person's folder. */
export function fill(d) {
  for (const f of ["Holiday 2025", "Invoices", "Music ideas", "School/History/Old essays"]) mkdirSync(join(d, f), { recursive: true }); const p = (n, s) => writeFileSync(join(d, n), s);
  p("Budget 2026.xlsx", "x".repeat(18200)); p("CV final (2).docx", "x".repeat(41000)); p("notes.txt", "one"); p("page 2.txt", "2"); p("page 10.txt", "10"); p("Song demo.mp3", "x".repeat(3200000)); p("setup.zip", "x".repeat(910000)); p("Letter to the landlord about the kitchen window and the broken heating.pdf", "%PDF-1.4"); p("beach.png", picture(320, 200, [70, 160, 230])); p("sunset.png", picture(200, 300, [240, 130, 70])); p("garden.png", picture(300, 300, [90, 200, 110]));
  p("Holiday 2025/ticket.pdf", "%PDF-1.4"); p("Holiday 2025/map.png", picture(300, 200, [200, 180, 90])); p("Invoices/invoice march.pdf", "%PDF-1.4"); p("School/History/Old essays/essay march.txt", "words"); return d;
}
export class Files extends Browser {
  constructor() { super(); this.root = join(this.dir, "stuff"); mkdirSync(this.root); }
  async start(at = this.root, settings = {}) {
    if (!existsSync(join(this.dir, "settings.json"))) writeFileSync(join(this.dir, "settings.json"), JSON.stringify({ theme: "dark", window: [40, 40, 1120, 720, 0], ...settings }));
    this.proc = hidden(join(this.dir, "pid"), FILES, this.args(at), { stdio: "ignore" }); this.exited = new Promise(r => this.proc.on("exit", r)); this.pid = await until(() => +readFileSync(join(this.dir, "pid"), "utf8"), "it to start");
    this.ps = hidden(join(this.dir, "pid2"), "powershell.exe", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", join(here, "uia.ps1"), "-ProcessId", String(this.pid)], { stdio: ["pipe", "pipe", "ignore"] }); this.waiting = []; createInterface({ input: this.ps.stdout }).on("line", l => this.waiting.shift()?.(JSON.parse(l))); this.ps.on("exit", () => { for (const w of this.waiting.splice(0)) w({ ok: false, error: "gone" }); });
    await until(async () => (await this.ui("windows")).length, "the window", 15000); return this;
  }
  args(at) { return ["--data-dir=" + this.dir, "--only-in=" + this.root, ...(at ? [at] : [])]; }
  /** Opens a folder the way another program would. On the hidden desktop too, or it couldn't see the copy already running. */
  open(at) { return new Promise((ok, no) => { const p = hidden(join(this.dir, "pid4"), FILES, this.args(at), { stdio: "ignore" }), t = setTimeout(() => { try { process.kill(+readFileSync(join(this.dir, "pid4"), "utf8")); } catch { } no(new Error("the second copy stayed open")); }, 9000); p.on("exit", () => { clearTimeout(t); ok(); }); }); }
  keys(k) { return this.ui("keys", { keys: k }); } has(n) { return this.ui("has", { name: n }); } sees(n, ms) { return until(() => this.has(n), n, ms); } gone(n) { return until(async () => !await this.has(n), n + " to go"); }
  async pick(n) { await this.sees(n); await this.ui("drag", { name: n, by: [0, 0] }); await sleep(150); }
  log() { try { return readFileSync(join(this.dir, "files.log"), "utf8"); } catch { return ""; } }
}

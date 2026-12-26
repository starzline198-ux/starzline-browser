import { button, call, dialog, empty, favicon, h, iconButton, link, page, searchBox, select, show, toast } from "./ui.js";
interface Entry { id: number; url: string; title: string; time: number; shown: string }
let text = "", when = "all", offset = 0, day = "", busy = false, done = false;
const list = h("div", { class: "list" }), more = h("div");
const midnight = (ago: number) => { const d = new Date(); d.setHours(0, 0, 0, 0); d.setDate(d.getDate() - ago); return d.getTime(); };
const ranges: Record<string, [number, number]> = { all: [0, 0], today: [midnight(0), 0], yesterday: [midnight(1), midnight(0)], week: [midnight(7), 0], month: [midnight(30), 0] };
const pick = h("input", { class: "input", type: "date", "aria-label": "Pick a day", style: { width: "150px" }, on: { change: () => { if (pick.value) { const d = new Date(pick.value + "T00:00"); const e = new Date(d); e.setDate(e.getDate() + 1); ranges.day = [d.getTime(), e.getTime()]; when = "day"; void load(true); } } } });
function label(t: number) { const d = new Date(t); const s = d.toLocaleDateString([], { weekday: "long", day: "numeric", month: "long", year: d.getFullYear() === new Date().getFullYear() ? undefined : "numeric" }); return t >= midnight(0) ? "Today, " + s : t >= midnight(1) ? "Yesterday, " + s : s; }
async function load(fresh = false) {
  if (busy && !fresh) return; busy = true; if (fresh) { offset = 0; day = ""; done = false; } const [from, to] = ranges[when]!, q = text + when;
  const r = await call<Entry[]>("history", { text, from, to, offset }); if (q !== text + when) { return; } if (fresh) list.replaceChildren(); offset += r.length; done = r.length < 150;
  for (const e of r) {
    const d = label(e.time); if (d !== day) { day = d; list.append(h("h3", { class: "day" }, d)); }
    const row = h("div", { class: "item" }, h("time", null, new Date(e.time).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" })), favicon(e.url), link(e.url, "main", h("span", { class: "t" }, e.title || e.shown), h("span", { class: "u" }, e.shown.split("/")[0]!)),
      h("span", { class: "acts" }, iconButton("x", "Remove from history", async () => { await call("history.delete", { ids: [e.id] }); row.remove(); offset--; }))); list.append(row);
  }
  if (!list.childElementCount) list.append(text || when !== "all" ? empty("Nothing found", "Try different words or another date.") : empty("No history yet", "Pages you visit will be listed here. Only this PC can see them.")); busy = false;
}
export async function clearDialog() {
  const what: [string, string, boolean][] = [["history", "Browsing history", true], ["cookies", "Cookies and site data (signs you out)", false], ["cache", "Cached pictures and files", true], ["downloads", "Download list (keeps the files)", false], ["passwords", "Saved passwords", false], ["autofill", "Form entries", false]];
  let hours = "1"; const boxes = what.map(([v, t, on]) => h("label", { class: "check" }, h("input", { type: "checkbox", value: v, checked: on }), t));
  const r = await dialog("Clear browsing data", [h("div", { class: "row" }, h("span", null, "From"), select("1", [["1", "the last hour"], ["24", "the last day"], ["168", "the last week"], ["0", "all time"]], "Time range", v => { hours = v; })), h("div", null, ...boxes)], [["", "Cancel"], ["ok", "Clear", "primary"]]);
  if (r !== "ok") return false; const chosen = boxes.map(b => b.querySelector("input")!).filter(i => i.checked).map(i => i.value); if (!chosen.length) return false; await call("clear", { hours: +hours, what: chosen }); toast("Cleared."); return true;
}
if (document.body.dataset.page === "history") {
  show(page("History", [searchBox("Search history", v => { text = v; void load(true); }), select("all", [["all", "Any time"], ["today", "Today"], ["yesterday", "Yesterday"], ["week", "Last 7 days"], ["month", "Last 30 days"]], "Date", v => { when = v; pick.value = ""; void load(true); }), pick, button("Clear", async () => { if (await clearDialog()) void load(true); }, "", "trash-2")], list, more)); void load(true);
  new IntersectionObserver(e => { if (e[0]!.isIntersecting && offset && !done) void load(); }, { rootMargin: "600px" }).observe(more);
}

import { button, call, empty, h, icon, iconButton, page, searchBox, show } from "./ui.js";
interface Item { id: string; name: string; url: string; state: string; time: number; canResume: boolean; there: boolean; status: string; done: number; site: string }
let text = "", timer = 0, drawn = ""; const list = h("div", { class: "list dls" }), icons = new Map<string, Promise<string | null>>(), live = new Map<string, (d: Item) => void>();
const midnight = (ago: number) => { const d = new Date(); d.setHours(0, 0, 0, 0); d.setDate(d.getDate() - ago); return d.getTime(); };
const day = (t: number) => t >= midnight(0) ? "Today" : t >= midnight(1) ? "Yesterday" : new Date(t).toLocaleDateString([], { day: "numeric", month: "long", year: new Date(t).getFullYear() === new Date().getFullYear() ? undefined : "numeric" });
const act = async (id: string, action: string) => { await call("downloads.do", { id, action }); await load(); };
function row(d: Item) {
  const open = d.state === "done" && d.there, run = d.state === "active" || d.state === "paused"; const pic = h("span", { class: "fi" }, icon("file", 26)); if (!icons.has(d.id)) icons.set(d.id, call<string | null>("downloads.icon", { id: d.id }));
  void icons.get(d.id)!.then(u => { if (u) pic.replaceChildren(h("img", { src: u, alt: "", width: 36, height: 36, draggable: false })); });
  const status = h("div", { class: "soft clip st" }), fill = h("i"), meter = h("span", { class: "meter", role: "progressbar", "aria-label": "Progress" }, fill);
  const update = (d: Item) => { status.textContent = d.state === "done" && !d.there ? "Moved or deleted" : d.status + (d.site ? " from " + d.site : ""); fill.style.width = d.done * 100 + "%"; meter.setAttribute("aria-valuenow", String(Math.round(d.done * 100))); }; update(d); live.set(d.id, update);
  const e = h("div", { class: "item dl" + (open ? " open" : "") + (run || open ? "" : " gone") + (d.state === "paused" ? " held" : ""), draggable: open }, pic, h("div", { class: "grow" }, open ? h("button", { class: "clip nm", type: "button", title: "Click to open, or drag it somewhere", on: { click: () => void act(d.id, "open") } }, d.name) : h("div", { class: "clip nm" }, d.name), status, run ? meter : null),
    h("span", { class: "acts stay" }, d.state === "active" && d.done < 1 ? iconButton("pause", "Pause", () => void act(d.id, "pause")) : null, d.state === "paused" || d.state === "failed" && d.canResume ? iconButton("play", "Resume", () => void act(d.id, "resume")) : null, d.state === "done" ? iconButton("folder", "Show in folder", () => void act(d.id, "folder")) : null, run ? iconButton("x", "Cancel", () => void act(d.id, "cancel")) : iconButton("x", "Remove from list", () => void act(d.id, "remove"))));
  // the page can't hand out files itself, so Starzline takes over the drag
  if (open) { e.addEventListener("dragstart", v => { v.preventDefault(); void call("downloads.drag", { id: d.id }); }); e.addEventListener("dblclick", v => { if (!(v.target as HTMLElement).closest("button")) void act(d.id, "open"); }); } return e;
}
async function load() {
  clearTimeout(timer); const all = await call<Item[]>("downloads"), some = all.filter(d => (d.name + d.site).toLowerCase().includes(text.toLowerCase()));
  // rows are only rebuilt when something other than progress changed, so the pointer never loses its place
  const now = text + "|" + some.map(d => d.id + d.state + d.canResume + d.there + (d.done < 1)).join(); if (now === drawn) for (const d of some) live.get(d.id)?.(d);
  else { drawn = now; live.clear(); let last = ""; const kids: HTMLElement[] = []; for (const d of some) { const t = day(d.time); if (t !== last) { last = t; kids.push(h("h3", { class: "day" }, t)); } kids.push(row(d)); } if (!some.length) kids.push(text ? empty("No downloads match", "Try a different word.") : empty("No downloads yet", "Files you save from the web will be listed here.")); list.replaceChildren(...kids); }
  if (all.some(d => d.state === "active")) timer = setTimeout(load, 500); // only while something is running
}
show(page("Downloads", [searchBox("Search downloads", v => { text = v; void load(); }), button("Clear finished", async () => { await call("downloads.clear"); await load(); })], list)); await load(); addEventListener("focus", () => void load());

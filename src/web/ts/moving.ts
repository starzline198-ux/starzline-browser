// Bringing things over from another browser. Used by the welcome page and by Settings.
import { button, call, h, oops, select } from "./ui.js";
interface Ext { id: string; name: string; access: string[]; icon: string | null; careful: boolean; old: boolean; wasOn: boolean }
interface Source { id: string; browser: string; profile: string; firefox: boolean }
interface Result { bookmarks: number; history: number; downloads: number; shortcuts: number; problems: string[] }
const n = (v: number, one: string, many: string) => v ? v.toLocaleString() + " " + (v === 1 ? one : many) : "";
export async function mover(done?: () => void) {
  const src = await call<Source[]>("import.sources"); if (!src.length) return h("p", { class: "soft" }, "No other browsers with saved history or bookmarks were found on this PC."); let id = src[0]!.id;
  const names: [string, string][] = src.map(s => [s.id, s.browser + (s.profile ? " (" + s.profile + ")" : "")]), checks = ([["bookmarks", "Bookmarks"], ["history", "Browsing and search history"], ["downloads", "Download list"], ["shortcuts", "Most visited sites, as shortcuts"]] as const).map(([v, t]) => h("label", { class: "check" }, h("input", { type: "checkbox", value: v, checked: true }), t)), out = h("div", { role: "status", style: { marginTop: "14px" } });
  const exts = h("div"); let ticks: [Ext, HTMLInputElement][] = [];
  const look = async () => {
    const from = id; ticks = []; exts.replaceChildren(); if (src.find(s => s.id === from)!.firefox) return; const all = await call<Ext[]>("extensions.found", { source: from }).catch(() => []); if (id !== from || !all.length) return;
    ticks = all.map(x => [x, h("input", { type: "checkbox", checked: x.wasOn && !x.careful && !x.old, disabled: x.old })]);
    exts.replaceChildren(h("h4", { style: { margin: "16px 0 4px" } }, "Extensions"), ...ticks.map(([x, tick]) => h("label", { class: "check ext" }, tick, x.icon ? h("img", { src: x.icon, alt: "", width: 20, height: 20 }) : null, h("span", null, x.name, h("small", null, x.old ? "An older kind that browsers no longer run" : x.careful ? "Copies don't update themselves, so think twice about this one" : x.access[0] ?? "")))));
  };
  const run = button("Bring it over", async () => {
    run.disabled = true; run.textContent = "Copying…"; const wanted = ticks.filter(([, i]) => i.checked && !i.disabled).map(([x]) => x), from = id; try { const r = await call<Result>("import.run", { id, what: checks.map(c => c.querySelector("input")!).filter(i => i.checked).map(i => i.value) }); const got = [n(r.bookmarks, "bookmark", "bookmarks"), n(r.history, "visit", "visits"), n(r.downloads, "download", "downloads"), n(r.shortcuts, "shortcut", "shortcuts")].filter(Boolean); let brought = 0;
      for (const x of wanted) { run.textContent = "Adding " + x.name + "…"; try { await call("extensions.bring", { source: from, id: x.id }); brought++; } catch (e) { r.problems.push(x.name + ": " + (e instanceof Error ? e.message : String(e))); } } if (brought) got.push(n(brought, "extension", "extensions")); out.replaceChildren(h("strong", null, got.length ? "Added " + got.join(", ") + "." : r.problems.length ? "" : "Everything was already here."), ...r.problems.map(p => h("p", { style: { color: "var(--danger)" } }, p))); done?.(); } catch (e) { oops(e); } run.disabled = false; run.textContent = "Bring it over";
  }, "primary");
  void look();
  return h("div", null, src.length > 1 ? h("div", { class: "row", style: { marginBottom: "10px" } }, h("span", null, "From"), select(id, names, "Browser", v => { id = v; void look(); })) : h("p", { style: { marginBottom: "8px" } }, "From " + names[0]![1]), ...checks, exts, h("div", { style: { marginTop: "14px" } }, run), out,
    h("p", { class: "soft", style: { marginTop: "16px", fontSize: "13px", maxWidth: "58ch" } }, "Your other browser isn't changed. Passwords and sign-ins can't be copied, because browsers lock them to themselves. Starzline offers to save each password the first time you sign in. Extensions come without their settings."));
}

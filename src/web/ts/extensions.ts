import { button, call, dialog, h, icon, iconButton, oops, page, show, toggle } from "./ui.js";
export interface Ext { id: string; name: string; version: string; access: string[]; icon: string | null; on: boolean; popup: boolean; options: boolean; careful: boolean; old: boolean; wasOn: boolean }
export const picture = (x: Ext, size = 24) => x.icon ? h("img", { src: x.icon, alt: "", width: size, height: size, style: { flex: "none" } }) : icon("puzzle", size - 4);
export const can = (x: Ext) => x.access.length ? h("ul", { class: "can" }, ...x.access.map(a => h("li", null, a))) : h("p", { class: "soft" }, "It doesn't ask for anything special.");
const list = h("div", { class: "list" });
async function load() {
  const all = await call<Ext[]>("extensions"); list.replaceChildren(...all.map(x => h("div", { class: "item", style: { minHeight: "60px" } }, picture(x), h("span", { class: "main" }, h("span", { class: "t" }, x.name), h("span", { class: "s" }, [x.version, x.access[0]].filter(Boolean).join(" · "))),
    x.popup && x.on ? button("Open", () => void call("extensions.open", { id: x.id })) : null, x.options && x.on ? iconButton("settings", "Settings for " + x.name, () => void call("extensions.open", { id: x.id, options: true })) : null,
    iconButton("trash-2", "Remove " + x.name, async () => { if (await dialog("Remove " + x.name + "?", [h("p", { class: "soft" }, "Its data will be deleted from Starzline.")], [["", "Cancel"], ["ok", "Remove", "primary"]]) === "ok") { await call("extensions.remove", { id: x.id }).catch(oops); await load(); } }), toggle(x.on, x.name, on => void call("extensions.toggle", { id: x.id, on }).catch(oops).then(load)))));
  if (!all.length) list.append(h("p", { class: "soft", style: { margin: "0 12px" } }, "You haven't added any yet. Shield, the ad and tracker blocker, is already built in. Add one below, or bring yours over from Chrome, Edge or Brave in Settings."));
}
/** Shows what it can do and adds it if the answer is yes. */
async function confirm(x: Ext, note: string, word = "Add") {
  const yes = await dialog(`${word} ${x.name}?`, [h("p", { style: { marginBottom: "8px" } }, "It will be able to:"), can(x), h("p", { class: "soft", style: { marginTop: "12px" } }, note)], [["", "Cancel"], ["ok", word, "primary"]]) === "ok"; await call("extensions.add", { yes }); if (yes) await Promise.all([load(), fill()]);
}
const add = (kind: string) => async () => { try { const x = await call<Ext | null>("extensions.choose", { kind }); if (x) await confirm(x, "Only add it if you trust where it came from. It won't update itself."); } catch (e) { oops(e); } };
interface Book { key: string; name: string; about: string; home: string; have: boolean }
const shelf = h("div", { class: "list" });
async function fill() {
  const all = await call<Book[]>("extensions.shelf"); shelf.replaceChildren(...all.map(b => {
    const get = (word: string) => { const go = button(word, async () => { go.disabled = true; go.textContent = "Getting it"; try { await confirm(await call<Ext>("extensions.fetch", { key: b.key }), `It comes from its maker, at ${b.home.slice(8)}. Come back here to update it.`, word); } catch (e) { oops(e); } go.disabled = false; go.textContent = word; }); return go; };
    const end = h("span", null, b.have ? h("span", { class: "soft" }, "Added") : get("Add")); if (b.have) void call<string | null>("extensions.newer", { key: b.key }).then(v => { if (v) end.replaceChildren(get("Update")); }).catch(() => { });
    return h("div", { class: "item", style: { minHeight: "60px" } }, h("span", { class: "main", style: { display: "grid", gap: "2px" } }, h("span", { class: "t", style: { fontWeight: "600" } }, b.name), h("span", { class: "s soft", style: { margin: "0" }, title: "From " + b.home.slice(8) }, b.about)), end);
  }));
}
show(page("Extensions", [button("Add from a file", add("file"), "", "file"), button("Add from a folder", add("folder"), "", "folder-plus")], list, h("h2", { style: { margin: "30px 12px 10px" } }, "Popular extensions"), shelf, h("p", { class: "soft", style: { margin: "26px 12px", maxWidth: "66ch" } }, "These come straight from their makers. The Chrome Web Store's own button doesn't work in Starzline, but you can copy the extensions you already have in Chrome, Edge or Brave from Settings, or add one that's offered as a download. Each one uses memory, so keep only the ones you use."))); await Promise.all([load(), fill()]);

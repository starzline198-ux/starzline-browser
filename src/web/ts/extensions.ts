import { button, call, dialog, empty, h, icon, iconButton, oops, page, show, toggle } from "./ui.js";
export interface Ext { id: string; name: string; version: string; access: string[]; icon: string | null; on: boolean; popup: boolean; options: boolean; careful: boolean; old: boolean; wasOn: boolean }
export const picture = (x: Ext, size = 24) => x.icon ? h("img", { src: x.icon, alt: "", width: size, height: size, style: { flex: "none" } }) : icon("puzzle", size - 4);
export const can = (x: Ext) => x.access.length ? h("ul", { class: "can" }, ...x.access.map(a => h("li", null, a))) : h("p", { class: "soft" }, "It doesn't ask for anything special.");
const list = h("div", { class: "list" });
async function load() {
  const all = await call<Ext[]>("extensions"); list.replaceChildren(...all.map(x => h("div", { class: "item", style: { minHeight: "60px" } }, picture(x), h("span", { class: "main" }, h("span", { class: "t" }, x.name), h("span", { class: "s" }, [x.version, x.access[0]].filter(Boolean).join(" · "))),
    x.popup && x.on ? button("Open", () => void call("extensions.open", { id: x.id })) : null, x.options && x.on ? iconButton("settings", "Settings for " + x.name, () => void call("extensions.open", { id: x.id, options: true })) : null,
    iconButton("trash-2", "Remove " + x.name, async () => { if (await dialog("Remove " + x.name + "?", [h("p", { class: "soft" }, "Its data will be deleted from Starzline.")], [["", "Cancel"], ["ok", "Remove", "primary"]]) === "ok") { await call("extensions.remove", { id: x.id }).catch(oops); await load(); } }), toggle(x.on, x.name, on => void call("extensions.toggle", { id: x.id, on }).catch(oops).then(load)))));
  if (!all.length) list.append(empty("No extensions", "Shield, the ad and tracker blocker, is already built in. You can bring others over from Chrome, Edge or Brave in Settings, or add them here."));
}
const add = (kind: string) => async () => {
  try {
    const x = await call<Ext | null>("extensions.choose", { kind }); if (!x) return;
    const yes = await dialog("Add " + x.name + "?", [h("p", { style: { marginBottom: "8px" } }, "It will be able to:"), can(x), h("p", { class: "soft", style: { marginTop: "12px" } }, "Only add it if you trust where it came from. It won't update itself.")], [["", "Cancel"], ["ok", "Add", "primary"]]) === "ok";
    await call("extensions.add", { yes }); if (yes) await load();
  } catch (e) { oops(e); }
};
show(page("Extensions", [button("Add from a file", add("file"), "", "file"), button("Add from a folder", add("folder"), "", "folder-plus")], list, h("p", { class: "soft", style: { margin: "26px 12px", maxWidth: "66ch" } }, "Starzline can't install from the Chrome Web Store. It can copy the extensions you already have in Chrome, Edge or Brave, and add ones that are offered as a download. Each one uses memory and doesn't update itself, so keep only the ones you use."))); await load();

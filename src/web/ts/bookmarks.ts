import { button, call, dialog, empty, favicon, field, h, icon, iconButton, input, link, oops, page, searchBox, show, toast } from "./ui.js";
interface Mark { id: string; title: string; url?: string; children?: Mark[] }
let root: { bar: Mark; other: Mark }, at = "bar", text = "", dragging = "";
const tree = h("nav", { class: "tree", "aria-label": "Folders" }), list = h("div", { class: "list" });
const find = (m: Mark, id: string): Mark | null => m.id === id ? m : (m.children ?? []).reduce<Mark | null>((r, c) => r ?? find(c, id), null), folder = () => find(root.bar, at) ?? find(root.other, at) ?? root.bar;
async function load() { root = await call("bookmarks"); await draw(); }
const act = async (cmd: string, args: object) => { try { await call(cmd, args); } catch (e) { oops(e); } await load(); };
async function edit(m: Mark | null, kind: "page" | "folder") {
  const name = input(m?.title ?? "", "Name", "Name"), url = input(m?.url ?? "", "example.com", "Address"), isPage = kind === "page";
  if (await dialog((m ? "Edit " : "Add ") + (isPage ? "bookmark" : "folder"), [field("Name", name), isPage ? field("Address", url) : null], [["", "Cancel"], ["save", "Save", "primary"]]) !== "save" || (isPage ? !url.value.trim() : !name.value.trim())) return;
  await act(m ? "bookmarks.edit" : "bookmarks.add", { id: m?.id, title: name.value.trim() || url.value.trim(), url: isPage ? url.value.trim() : undefined, folder: at });
}
async function remove(m: Mark) { if (m.children?.length && await dialog("Delete “" + m.title + "”?", [h("p", { class: "soft" }, "The " + m.children.length + (m.children.length === 1 ? " item" : " items") + " inside will be deleted too.")], [["", "Cancel"], ["ok", "Delete", "primary"]]) !== "ok") return; await act("bookmarks.remove", { id: m.id }); }
function dropInto(e: HTMLElement, id: string) { e.addEventListener("dragover", v => { if (dragging) { v.preventDefault(); e.classList.add("over"); } }); e.addEventListener("dragleave", () => e.classList.remove("over")); e.addEventListener("drop", v => { v.preventDefault(); v.stopPropagation(); e.classList.remove("over"); if (dragging && dragging !== id) void act("bookmarks.move", { id: dragging, folder: id, index: -1 }); }); }
function branch(m: Mark, depth: number): HTMLElement[] { const b = h("button", { type: "button", "aria-current": String(m.id === at && !text), style: { paddingLeft: 10 + depth * 16 + "px" }, on: { click: () => { at = m.id; text = ""; void draw(); } } }, icon("folder", 16), h("span", { class: "clip" }, m.title)); dropInto(b, m.id); return [b, ...(m.children ?? []).filter(c => c.children).flatMap(c => branch(c, depth + 1))]; }
async function draw() {
  tree.replaceChildren(...branch(root.bar, 0), ...branch(root.other, 0)); const items = text ? await call<Mark[]>("bookmarks.search", { text }) : folder().children ?? [];
  list.replaceChildren(...items.map((m, n) => {
    const main = m.children ? h("button", { class: "main", type: "button", style: { border: "0", background: "none", padding: "0", textAlign: "left" }, on: { click: () => { at = m.id; void draw(); } } }, h("span", { class: "t" }, m.title)) : link(m.url!, "main", h("span", { class: "t" }, m.title || m.url!), h("span", { class: "u" }, m.url!.replace(/^https?:\/\/(www\.)?/, "")));
    const row = h("div", { class: "item", draggable: true, on: { dragstart: () => { dragging = m.id; }, dragend: () => { dragging = ""; } } }, m.children ? icon("folder", 18) : favicon(m.url!), main, h("span", { class: "acts" }, text ? null : iconButton("arrow-up", "Move up", () => void act("bookmarks.move", { id: m.id, folder: at, index: Math.max(0, n - 1) })), iconButton("pencil", "Edit", () => void edit(m, m.children ? "folder" : "page")), iconButton("trash-2", "Delete", () => void remove(m))));
    if (m.children) dropInto(row, m.id); else if (!text) { row.addEventListener("dragover", e => { if (dragging) { e.preventDefault(); row.classList.add("before"); } }); row.addEventListener("dragleave", () => row.classList.remove("before")); row.addEventListener("drop", e => { e.preventDefault(); if (dragging) void act("bookmarks.move", { id: dragging, folder: at, index: n }); }); } return row;
  }));
  if (!items.length) list.append(text ? empty("No bookmarks match", "Try a different word.") : empty("This folder is empty", "Press Ctrl+D on any page to bookmark it."));
}
show(page("Bookmarks", [searchBox("Search bookmarks", v => { text = v; void draw(); }), button("Add", () => void edit(null, "page"), "", "plus"), iconButton("folder-plus", "Add folder", () => void edit(null, "folder")), iconButton("import", "Import from a file", async () => { const n = await call<number | null>("bookmarks.importFile"); if (n !== null) { toast(n === 1 ? "Added 1 bookmark." : "Added " + n + " bookmarks."); await load(); } }), iconButton("upload", "Export to a file", async () => { if (await call("bookmarks.exportFile")) toast("Exported."); })], h("div", { class: "bm" }, tree, list))); await load();

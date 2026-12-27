// Shared by every Starzline page: talking to the browser, building elements, and a few small controls.
// Pages build elements directly and never use innerHTML, so a page title from the web can't become markup.
import { icons } from "./icons.js";

declare global { interface Window { chrome: { webview: { postMessage(m: unknown): void; addEventListener(t: "message", f: (e: MessageEvent) => void): void } } } }

let next = 1;
const waiting = new Map<number, { ok(v: unknown): void; no(e: Error): void }>();
window.chrome.webview.addEventListener("message", e => {
  const m = e.data as { id?: number; result?: unknown; error?: string };
  const w = m.id === undefined ? undefined : waiting.get(m.id);
  if (!w) return;
  waiting.delete(m.id!);
  if (m.error !== undefined) w.no(new Error(m.error)); else w.ok(m.result);
});
export function call<T = unknown>(cmd: string, args: object = {}): Promise<T> {
  return new Promise((ok, no) => { const id = next++; waiting.set(id, { ok: ok as (v: unknown) => void, no }); window.chrome.webview.postMessage({ id, cmd, args }); });
}

export interface Shortcut { id: string; title: string; url: string }
export interface Settings {
  theme: string; accent: string; density: string; tabStyle: string; siteTint: boolean; pageZoom: number; bookmarkBar: string; showHome: boolean; background: string; backgroundDim: number; showClock: boolean; showRecent: boolean; showBookmarks: boolean; shortcuts: Shortcut[];
  startup: string; homepage: string; searchEngine: string; customSearchUrl: string; suggestions: boolean; suspendEnabled: boolean; suspendMinutes: number; freezeEnabled: boolean; memoryMode: string; suspendPinned: boolean; neverSuspend: string[];
  tracking: string; savePasswords: boolean; autofill: boolean; blockPopups: boolean; shield: boolean; shieldOff: string[]; downloadPath: string; askDownload: boolean; aiProvider: string; aiBaseUrl: string; aiModel: string; aiButton: boolean; updateCheck: boolean;
}
export interface Init { settings: Settings; engine: string; version: string; runtime: string; isPrivate: boolean }

/** What the page needs to begin with. Starzline writes it into the page. */
export const init = async (): Promise<Init> => { const e = document.getElementById("init"); return e ? JSON.parse(e.textContent!) as Init : call<Init>("init"); };

type Child = Node | string | null | undefined | false;
type Props = { class?: string; title?: string; on?: Record<string, (e: any) => void>; style?: Partial<CSSStyleDeclaration>; [k: string]: unknown };
export function h<K extends keyof HTMLElementTagNameMap>(tag: K, props: Props | null = null, ...kids: Child[]): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props ?? {})) {
    if (v === undefined || v === null || v === false) continue;
    if (k === "on") for (const [n, f] of Object.entries(v as Record<string, EventListener>)) e.addEventListener(n, f);
    else if (k === "style") Object.assign(e.style, v);
    else if (k in e && k !== "list" && typeof v !== "string") (e as unknown as Record<string, unknown>)[k] = v;
    else e.setAttribute(k === "class" ? "class" : k, String(v));
  }
  e.append(...kids.filter((c): c is Node | string => !!c || c === ""));
  return e;
}
const NS = "http://www.w3.org/2000/svg";
export function icon(name: string, size = 18): SVGSVGElement {
  const s = document.createElementNS(NS, "svg"), p = document.createElementNS(NS, "path");
  s.setAttribute("viewBox", "0 0 24 24"); s.setAttribute("width", String(size)); s.setAttribute("height", String(size)); s.setAttribute("class", "icon"); s.setAttribute("aria-hidden", "true");
  p.setAttribute("d", icons[name] ?? ""); s.append(p); return s;
}
/** Orb, the assistant: a lit sphere with two eyes. */
export function orb(size = 18): SVGSVGElement {
  const s = document.createElementNS(NS, "svg"), add = (n: string, a: Record<string, string>) => { const e = document.createElementNS(NS, n); for (const [k, v] of Object.entries(a)) e.setAttribute(k, v); s.append(e); };
  s.setAttribute("viewBox", "0 0 24 24"); s.setAttribute("width", String(size)); s.setAttribute("height", String(size)); s.setAttribute("aria-hidden", "true"); s.style.flex = "none";
  add("circle", { cx: "12", cy: "12", r: "11", fill: "var(--accent)" }); add("ellipse", { cx: "8.4", cy: "6.2", rx: "4.4", ry: "2.7", fill: "#fff", opacity: ".5" }); for (const x of ["7.6", "13.2"]) add("rect", { x, y: "7.8", width: "3.2", height: "7.2", rx: "1.6", fill: "#171D33" }); return s;
}
export function star(size = 18): SVGSVGElement {
  const s = icon("", size); s.setAttribute("class", "star"); s.firstElementChild!.setAttribute("d", "M9 2 C9.7 8.6 10.6 10.1 14.9 10.9 L23.8 11.3 L23.8 12.7 L14.9 13.1 C10.6 13.9 9.7 15.4 9 22 C8.3 15.4 7.4 13.9 0.2 12 C7.4 10.1 8.3 8.6 9 2 Z"); return s;
}
/** Nearly black icons would disappear in the dark theme, so they get a light backing there. */
function murky(img: HTMLImageElement) {
  const c = document.createElement("canvas"); c.width = c.height = 16; const x = c.getContext("2d")!; x.drawImage(img, 0, 0, 16, 16); const d = x.getImageData(0, 0, 16, 16).data; let n = 0, light = 0;
  for (let i = 0; i < d.length; i += 4) if (d[i + 3]! > 100) { n++; if (Math.max(d[i]!, d[i + 1]!, d[i + 2]!) > 95) light++; } return n > 0 && light * 12 < n;
}
export function favicon(url: string, size = 18): HTMLElement {
  const box = h("span", { class: "fav", style: { width: size + "px", height: size + "px" } });
  const img = h("img", { src: "/favicon?u=" + encodeURIComponent(url), alt: "", width: size, height: size, on: { load: () => { if (murky(img)) box.classList.add("murky"); }, error: () => img.replaceWith(h("span", { class: "letter", style: { fontSize: size * .6 + "px" } }, letter(url))) } });
  box.append(img); return box;
}
function letter(url: string): string { try { return new URL(url).hostname.replace(/^www\./, "")[0]!.toUpperCase(); } catch { return "?"; } }

export const button = (label: string, run: () => void, kind = "", ic?: string) => h("button", { class: "btn " + kind, type: "button", on: { click: run } }, ic ? icon(ic, 16) : null, label);
export const iconButton = (ic: string, label: string, run: (e: MouseEvent) => void) => h("button", { class: "ib", type: "button", title: label, "aria-label": label, on: { click: run } }, icon(ic, 16));
export function toggle(on: boolean, label: string, change: (on: boolean) => void) {
  const b = h("button", { class: "toggle", type: "button", role: "switch", "aria-checked": String(on), "aria-label": label, on: { click: () => { on = !on; b.setAttribute("aria-checked", String(on)); change(on); } } }, h("span"));
  return b;
}
export function select(value: string, options: [string, string][], label: string, change: (v: string) => void) {
  const s = h("select", { "aria-label": label, on: { change: () => change(s.value) } }, ...options.map(([v, t]) => h("option", { value: v }, t))); s.value = value;
  return h("span", { class: "select" }, s, icon("chevron-down", 14));
}
export function segmented(value: string, options: [string, string][], label: string, change: (v: string) => void) {
  const g = h("div", { class: "seg", role: "radiogroup", "aria-label": label });
  for (const [v, t] of options) g.append(h("button", { type: "button", role: "radio", "aria-checked": String(v === value), on: { click: (e: MouseEvent) => { for (const x of g.children) x.setAttribute("aria-checked", String(x === e.currentTarget)); change(v); } } }, t));
  return g;
}
export function input(value: string, placeholder: string, label: string, done?: (v: string) => void) {
  const i = h("input", { class: "input", type: "text", value, placeholder, "aria-label": label, spellcheck: "false", autocomplete: "off", on: { change: () => done?.(i.value.trim()), keydown: (e: KeyboardEvent) => { if (e.key === "Enter" && done) i.blur(); } } }); return i;
}
export function searchBox(placeholder: string, change: (v: string) => void) {
  let t = 0; const i = h("input", { type: "search", placeholder, "aria-label": placeholder, spellcheck: "false", on: { input: () => { clearTimeout(t); t = setTimeout(() => change(i.value.trim()), 140); } } });
  return h("label", { class: "search" }, icon("search", 16), i);
}

let toastTimer = 0;
export function toast(text: string) {
  document.querySelector(".toast")?.remove(); clearTimeout(toastTimer); const t = h("div", { class: "toast", role: "status" }, text); document.body.append(t); toastTimer = setTimeout(() => t.remove(), 3200);
}
export const oops = (e: unknown) => toast(e instanceof Error ? e.message : "That didn't work");

/** A dialog. Resolves with the pressed button's value, or null if it was dismissed. */
export function dialog(title: string, body: Child[], buttons: [string, string, string?][]): Promise<string | null> {
  return new Promise(res => {
    const d = h("dialog", { class: "dialog", on: { close: () => { d.remove(); res(d.returnValue || null); }, click: (e: MouseEvent) => { if (e.target === d) d.close(""); } } },
      h("form", { method: "dialog" }, h("h2", null, title), ...body, h("div", { class: "row end" }, ...buttons.map(([v, t, k]) => h("button", { class: "btn " + (k ?? ""), value: v, type: k === "primary" ? "submit" : "button", on: { click: (e: Event) => { e.preventDefault(); d.close(v); } } }, t)))));
    d.querySelector("form")!.addEventListener("submit", e => { e.preventDefault(); d.close(buttons.find(b => b[2] === "primary")?.[0] ?? ""); });
    document.body.append(d); d.showModal(); d.querySelector<HTMLInputElement>("input")?.select();
  });
}
export function field(label: string, control: HTMLElement) { return h("label", { class: "field" }, h("span", null, label), control); }

export const bytes = (b: number) => b >= 2 ** 30 ? (b / 2 ** 30).toFixed(2) + " GB" : b >= 2 ** 20 ? Math.round(b / 2 ** 20) + " MB" : Math.round(b / 1024) + " KB";
export const show = (...kids: Child[]) => { document.body.querySelectorAll(":scope > :not(script)").forEach(e => e.remove()); document.body.prepend(...kids.filter((c): c is Node => !!c)); };
export const newTab = (e: MouseEvent) => e.ctrlKey || e.button === 1;
export const go = (text: string, inNew = false) => call("go", { text, newTab: inNew });
/** A link to a website that opens through the browser, so ctrl-click and middle-click behave. */
export function link(url: string, cls: string, ...kids: Child[]) {
  return h("a", { class: cls, href: url, on: { click: (e: MouseEvent) => { e.preventDefault(); void go(url, newTab(e)); }, auxclick: (e: MouseEvent) => { if (e.button === 1) { e.preventDefault(); void go(url, true); } } } }, ...kids);
}
export async function retheme() {
  const t = await call<{ look: string; accent: string; onAccent: string; accentText: string }>("theme"), r = document.documentElement;
  r.dataset.theme = t.look; r.style.setProperty("--accent", t.accent); r.style.setProperty("--on-accent", t.onAccent); r.style.setProperty("--accent-text", t.accentText);
}
export const page = (title: string, tools: Child[], ...kids: Child[]) => h("main", { class: "page" }, h("header", { class: "head" }, h("h1", null, title), h("div", { class: "row" }, ...tools)), ...kids);
export const empty = (title: string, text: string) => h("div", { class: "empty" }, h("strong", null, title), h("p", null, text));

import { WALLS, wallUrl } from "./walls.js";
import { call, dialog, favicon, field, go, h, icon, iconButton, init, input, link, newTab, oops, segmented, show, star, toggle, type Settings, type Shortcut } from "./ui.js";

const { settings: first, isPrivate, engine } = await init();
let s: Settings = first;
const set = async (key: string, value: unknown) => { try { s = await call<Settings>("settings.set", { key, value }); } catch (e) { oops(e); } };

function clock() {
  const t = h("div", { class: "clock" }), d = h("div", { class: "date" });
  const tick = () => { const n = new Date(); t.textContent = n.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" }); d.textContent = n.toLocaleDateString([], { weekday: "long", day: "numeric", month: "long" }); setTimeout(tick, 60050 - n.getTime() % 60000); };
  tick(); return h("div", null, t, d);
}

function searchBar() {
  let items: { kind: string; text: string; url: string; detail: string }[] = [], at = -1, asked = 0, typed = "";
  const list = h("div", { class: "sugs", role: "listbox", hidden: true });
  const box = h("input", { type: "text", placeholder: `Search ${engine} or type an address`, "aria-label": "Search or type an address", autocomplete: "off", spellcheck: "false", on: { input: ask, keydown: key, blur: () => setTimeout(() => { list.hidden = true; }, 120) } });
  async function ask() {
    typed = box.value; const n = ++asked; at = -1; if (!typed.trim()) { list.hidden = true; return; }
    const r = await call<typeof items>("suggest", { text: typed }).catch(() => []); if (n !== asked) return; items = r;
    list.replaceChildren(...items.map((i, k) => h("button", { type: "button", role: "option", tabindex: "-1", on: { mousedown: (e: MouseEvent) => { e.preventDefault(); pick(k, newTab(e)); } } }, icon(i.kind === "search" ? "search" : i.kind === "bookmark" ? "star" : "clock", 16), h("span", { class: "clip" }, i.text), i.detail ? h("span", { class: "soft clip" }, i.detail) : null)));
    list.hidden = !items.length;
  }
  function pick(k: number, nt: boolean) { void go(k < 0 ? box.value : items[k]!.url, nt); }
  function key(e: KeyboardEvent) {
    if (e.key === "Enter" && box.value.trim()) pick(list.hidden ? -1 : at, e.altKey);
    else if (e.key === "Escape") list.hidden = true;
    else if ((e.key === "ArrowDown" || e.key === "ArrowUp") && !list.hidden) {
      e.preventDefault(); at += e.key === "ArrowDown" ? 1 : -1; if (at >= items.length) at = -1; if (at < -1) at = items.length - 1;
      [...list.children].forEach((c, k) => c.setAttribute("aria-selected", String(k === at))); box.value = at < 0 ? typed : items[at]!.text;
    }
  }
  return h("div", { class: "bar" }, h("div", { class: "box" }, star(17), box), list);
}

async function editShortcut(x?: Shortcut) {
  const name = input(x?.title ?? "", "Name", "Name"), url = input(x?.url ?? "", "example.com", "Address");
  const r = await dialog(x ? "Edit shortcut" : "Add shortcut", [field("Name", name), field("Address", url)], [...(x ? [["remove", "Remove", "danger"] as [string, string, string]] : []), ["", "Cancel"], ["save", "Save", "primary"]]);
  if (r === "remove") await set("shortcuts", s.shortcuts.filter(y => y.id !== x!.id));
  if (r === "save" && url.value.trim()) {
    const u = /^https?:\/\//i.test(url.value.trim()) ? url.value.trim() : "https://" + url.value.trim(); let title = name.value.trim(); try { title ||= new URL(u).hostname.replace(/^www\./, ""); } catch { oops(new Error("That isn't a web address")); return; }
    await set("shortcuts", x ? s.shortcuts.map(y => y.id === x.id ? { ...y, title, url: u } : y) : [...s.shortcuts, { id: crypto.randomUUID().replaceAll("-", ""), title, url: u }]);
  }
  draw();
}

function tiles() {
  let from = -1; const box = h("div", { class: "tiles" });
  s.shortcuts.forEach((x, n) => {
    const a = link(x.url, "tile", h("span", { class: "plate" }, favicon(x.url, 22)), h("span", { class: "name clip" }, x.title), iconButton("pencil", "Edit " + x.title, e => { e.preventDefault(); e.stopPropagation(); void editShortcut(x); })); a.draggable = true;
    a.addEventListener("dragstart", () => { from = n; a.classList.add("drag"); }); a.addEventListener("dragend", () => a.classList.remove("drag")); a.addEventListener("dragover", e => { if (from >= 0) e.preventDefault(); });
    a.addEventListener("drop", async e => { e.preventDefault(); if (from < 0 || from === n) return; const l = [...s.shortcuts], [m] = l.splice(from, 1); l.splice(n, 0, m!); await set("shortcuts", l); draw(); });
    a.addEventListener("keydown", async e => { const by = e.altKey && e.key === "ArrowRight" ? 1 : e.altKey && e.key === "ArrowLeft" ? -1 : 0; if (!by || !s.shortcuts[n + by]) return; e.preventDefault(); const l = [...s.shortcuts]; [l[n], l[n + by]] = [l[n + by]!, l[n]!]; await set("shortcuts", l); draw(); document.querySelectorAll<HTMLElement>(".tile")[n + by]?.focus(); });
    box.append(a);
  });
  if (s.shortcuts.length < 15) box.append(h("button", { class: "tile", type: "button", on: { click: () => void editShortcut() } }, h("span", { class: "plate soft" }, icon("plus", 19)), h("span", { class: "name soft" }, "Add")));
  return box;
}

type Entry = { url: string; title: string; shown: string };
type Mark = { url?: string; title: string; children?: Mark[] };
const rows = (title: string, list: Entry[]) => list.length ? h("section", null, h("h3", null, title), h("div", { class: "list" }, ...list.map(r => link(r.url, "item", favicon(r.url), h("span", { class: "main" }, h("span", { class: "t" }, r.title), h("span", { class: "u" }, r.shown)))))) : null;

let sheet: HTMLElement | null = null;
const APPS: [string, string, string][] = [["Account", "user", "https://myaccount.google.com/"], ["Search", "search", "https://www.google.com/"], ["Maps", "map-pin", "https://maps.google.com/"], ["YouTube", "circle-play", "https://www.youtube.com/"], ["Play", "shopping-bag", "https://play.google.com/"], ["News", "newspaper", "https://news.google.com/"], ["Gmail", "mail", "https://mail.google.com/mail/"], ["Meet", "video", "https://meet.google.com/"], ["Chat", "message-square", "https://chat.google.com/"], ["Drive", "folder", "https://drive.google.com/"], ["Calendar", "calendar", "https://calendar.google.com/"], ["Photos", "image", "https://photos.google.com/"], ["Docs", "file-text", "https://docs.google.com/document/"], ["Sheets", "table", "https://docs.google.com/spreadsheets/"], ["Translate", "languages", "https://translate.google.com/"]];
let apps: HTMLElement | null = null;
function googleApps() {
  if (apps) { apps.remove(); apps = null; return; }
  apps = h("div", { class: "sheet gapps", role: "dialog", "aria-label": "Google apps" }, ...APPS.map(([n, i, u]) => link(u, "tile", h("span", { class: "plate" }, icon(i, 19)), h("span", { class: "name clip" }, n)))); document.body.append(apps); apps.querySelector("a")?.focus();
}
const shutApps = () => { if (apps) googleApps(); };
document.addEventListener("click", e => { if (apps && !apps.contains(e.target as Node)) shutApps(); }); document.addEventListener("keydown", e => { if (e.key === "Escape" && apps) { shutApps(); document.querySelector<HTMLElement>(".apps button")?.focus(); } });

const shutSheet = () => { sheet?.remove(); sheet = null; };
document.addEventListener("pointerdown", e => { const t = e.target as Element; if (sheet && !sheet.contains(t) && !t.closest("footer,dialog")) shutSheet(); }); document.addEventListener("keydown", e => { if (e.key === "Escape" && sheet) { shutSheet(); document.querySelector<HTMLElement>("footer button")?.focus(); } });
function customise() { if (sheet) shutSheet(); else { sheet = panel(); document.body.append(sheet); sheet.querySelector<HTMLElement>("button")?.focus({ preventScroll: true }); } }
let photo = Date.now();
function panel() {
  const pick = async (b: string) => { if (b === "image") { try { if (!await call("background.pick")) return; photo = Date.now(); s = await call<Settings>("settings.get"); } catch (e) { oops(e); return; } } else await set("background", b); draw(); if (sheet) { const old = sheet, y = old.scrollTop; sheet = panel(); sheet.classList.add("kept"); old.replaceWith(sheet); sheet.scrollTop = y; sheet.querySelector<HTMLElement>(".swatch[aria-checked=true]")?.focus({ preventScroll: true }); } };
  const opt = (t: string, c: HTMLElement) => h("div", { class: "opt" }, h("span", null, t), c), flip = (k: "showClock" | "showRecent" | "showBookmarks", t: string) => { const b = toggle(s[k], t, async v => { await set(k, v); draw(); }), o = opt(t, b); o.classList.add("tap"); o.addEventListener("click", e => { if (!b.contains(e.target as Node)) b.click(); }); return o; };
  const swatch = (v: string, t: string, face: HTMLElement) => h("button", { class: "swatch", type: "button", role: "radio", "aria-checked": String(s.background === v), on: { click: () => void pick(v) } }, face, t);
  const dim = h("input", { type: "range", min: "0", max: "80", value: String(s.backgroundDim), "aria-label": "Darken photo", style: { accentColor: "var(--accent)" }, on: { input: () => { const d = document.querySelector<HTMLElement>(".dim"); if (d) d.style.opacity = String(+dim.value / 100); }, change: () => void set("backgroundDim", +dim.value) } });
  return h("div", { class: "sheet", role: "dialog", "aria-label": "Customise this page" }, h("div", { class: "row" }, h("h2", { class: "grow" }, "Customise"), iconButton("x", "Close", shutSheet)),
    h("div", { class: "swatches", role: "radiogroup", "aria-label": "Background" }, ...([["sky", "Night sky"], ["plain", "Plain"], ["dusk", "Dusk"], ["tide", "Tide"], ["moss", "Moss"], ["image", "Your photo"]] as const).map(([v, t]) => swatch(v, t, h("i", { "data-s": v }, v === "image" ? icon("image", 20) : null)))),
    ...WALLS.length ? [h("h3", { class: "soft" }, "Wallpapers"), h("div", { class: "swatches", role: "radiogroup", "aria-label": "Wallpapers" }, ...WALLS.map(w => swatch(w.id, w.name, h("i", { style: { background: `url(/walls/${w.id}-s.webp) center/cover` } }))))] : [],
    s.background === "image" ? opt("Darken photo", dim) : null, flip("showClock", "Clock and date"), flip("showRecent", "Recently visited"), flip("showBookmarks", "Bookmarks"),
    opt("Theme", segmented(s.theme, [["system", "Auto"], ["light", "Light"], ["dark", "Dark"], ["blue", "Blue"]], "Theme", async v => { await set("theme", v); location.reload(); })));
}

const page = h("div", { class: "nt" });
async function draw() {
  const wall = isPrivate ? undefined : WALLS.find(w => w.id === s.background), bg = isPrivate ? "sky" : wall ? "image" : s.background, onColour = ["dusk", "tide", "moss", "image"].includes(bg); page.dataset.bg = bg; page.className = "nt" + (page.childElementCount ? " drawn" : "") + (bg === "image" ? " photoed" : "") + (onColour ? " onphoto" : "");
  const back: HTMLElement[] = []; let sky: HTMLCanvasElement | null = null;
  if (bg === "image") {
    // the picture already on screen is kept, so changing something else never makes it blink
    const src = wall ? wallUrl(wall) : "/background?" + photo, old = page.querySelector<HTMLImageElement>("img.photo"); back.push(old?.getAttribute("src") === src ? old : h("img", { class: "photo fresh" + (wall?.pixel ? " pixel" : ""), src, alt: "", on: { animationend: (e: Event) => (e.target as Element).classList.remove("fresh") } }), h("div", { class: "dim", style: { opacity: String(wall ? wall.veil : s.backgroundDim / 100) } }));
  } else back.push(h("div", { class: "skyfill" }), h("div", { class: "ground" }));
  if (bg === "sky") back.push(sky = h("canvas"));
  if (isPrivate) {
    page.replaceChildren(...back, h("div", { class: "line" }), h("div", { class: "above" }, h("h1", null, "Private window")), searchBar(),
      h("div", { class: "below pv" }, h("p", null, "When you close this window, Starzline forgets the pages you visited, cookies, and anything you typed into forms. Files you download and bookmarks you add are kept."), h("p", null, "This hides your activity from other people who use this PC. It doesn't make you anonymous: websites, your internet provider, and whoever runs your network can still see what you do.")));
  } else {
    page.replaceChildren(...back, h("div", { class: "line" }), h("div", { class: "above" }, s.showClock ? clock() : null), searchBar(), h("div", { class: "below" }, tiles()), h("nav", { class: "apps", "aria-label": "Google" }, link("https://mail.google.com/mail/", "", "Gmail"), link("https://www.google.com/imghp", "", "Images"), iconButton("grip", "Google apps", e => { e.stopPropagation(); googleApps(); })), h("div", { class: "brand" }, star(13), "Starzline"), h("footer", null, h("button", { class: "ib", type: "button", title: "Customise this page", "aria-label": "Customise this page", on: { click: customise } }, icon("sliders-horizontal", 17))));
  }
  if (sky) { const c = sky; const m = await import("./sky.js"); m.paint(c, document.documentElement.dataset.theme === "light", isPrivate); }
  if (isPrivate) return;
  const below = page.querySelector(".below")!;
  if (s.showBookmarks) { const b = await call<{ bar: Mark }>("bookmarks"); const l = (b.bar.children ?? []).filter(m => m.url).slice(0, 8).map(m => ({ url: m.url!, title: m.title, shown: new URL(m.url!).hostname.replace(/^www\./, "") })); const r = rows("Bookmarks", l); if (r) below.append(r); }
  if (s.showRecent) { const r = rows("Recently visited", await call<Entry[]>("recent")); if (r) below.append(r); }
}
show(page); await draw(); requestAnimationFrame(() => setTimeout(() => void call("ready")));
let resize = 0; addEventListener("resize", () => { clearTimeout(resize); resize = setTimeout(async () => { const c = page.querySelector("canvas"); if (c) (await import("./sky.js")).paint(c, document.documentElement.dataset.theme === "light", isPrivate); }, 150); });

// the stars lean a little towards the pointer, and are still again as soon as it stops
{ let at = 0, to = 0, going = false; const calm = matchMedia("(prefers-reduced-motion: reduce)");
  const step = () => { at += (to - at) * .09; const c = page.querySelector("canvas"); if (c) c.style.transform = `translateX(${at.toFixed(2)}px)`; if (c && Math.abs(to - at) > .05) requestAnimationFrame(step); else going = false; };
  addEventListener("pointermove", e => { if (calm.matches || page.dataset.bg !== "sky") return; to = (.5 - e.clientX / innerWidth) * 18; if (!going) { going = true; requestAnimationFrame(step); } }, { passive: true }); }

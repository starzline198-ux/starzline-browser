import { button, call, h, input, oops, retheme, segmented, show, star, toggle, type Init, type Settings } from "./ui.js";
import { mover } from "./moving.js";
import { accents } from "./settings.js";
const { settings } = await call<Init>("init"); let s: Settings = settings, step = 0;
const set = async (key: string, value: unknown) => { try { s = await call<Settings>("settings.set", { key, value }); } catch (e) { oops(e); } };
const finish = () => void call("welcome.done"), bar = h("i"), dot = star(17), body = h("div"), line = h("div", { class: "steps" }, bar, dot as unknown as Node), sky = h("canvas");
const paint = async () => (await import("./sky.js")).paint(sky, document.documentElement.dataset.theme === "light", false);
const steps: (() => Promise<HTMLElement> | HTMLElement)[] = [
  async () => h("div", null, h("h1", null, "Welcome to Starzline"), h("p", { class: "lead" }, "Bring your things with you, so it feels like home from the first tab."), await mover()),
  () => {
    const looks = h("div", { class: "looks", role: "radiogroup", "aria-label": "Theme" }); for (const [v, t, c] of [["dark", "Dark", "linear-gradient(#141A2B 26%,#20283F 26%)"], ["light", "Light", "linear-gradient(#D3DBEC 26%,#F8F9FD 26%)"], ["system", "Match Windows", "linear-gradient(105deg,#20283F 50%,#F8F9FD 50.5%)"]] as const) looks.append(h("button", { type: "button", role: "radio", "aria-checked": String(s.theme === v), on: { click: async (e: MouseEvent) => { for (const x of looks.children) x.setAttribute("aria-checked", String(x === e.currentTarget)); await set("theme", v); await retheme(); await paint(); } } }, h("i", { style: { background: c } }), t));
    return h("div", null, h("h1", null, "Choose a look"), h("p", { class: "lead" }, "The accents are named after stars, and are close to their real colours. You can change all of this later."), looks, accents(s.accent, async v => { await set("accent", v); await retheme(); }));
  },
  () => {
    const opt = (t: string, small: string, c: HTMLElement) => h("div", { class: "opt2" }, h("div", null, t, h("small", null, small)), c), home = input(s.homepage, "example.com", "Homepage address", async v => { await set("homepage", v); home.value = s.homepage; }); home.style.width = "220px"; home.hidden = !s.homepage;
    return h("div", null, h("h1", null, "A few choices"), h("p", { class: "lead" }, "These defaults suit most people."),
      opt("Search with Google", "Used by the address bar and new tabs.", segmented(s.searchEngine === "google" ? "google" : "duckduckgo", [["google", "Google"], ["duckduckgo", "DuckDuckGo"]], "Search engine", v => void set("searchEngine", v))),
      opt("Save memory", "Tabs you haven't used for " + s.suspendMinutes + " minutes are suspended, and reload when you go back to them.", toggle(s.suspendEnabled, "Save memory", v => void set("suspendEnabled", v))), opt("Block ads and trackers", "Pages load faster and use less memory.", toggle(s.shield, "Block ads and trackers", v => void set("shield", v))),
      opt("Homepage", "Where the home button goes.", h("div", { class: "row" }, home, segmented(s.homepage ? "own" : "new", [["new", "New tab"], ["own", "A website"]], "Homepage", v => { home.hidden = v === "new"; if (v === "new") { home.value = ""; void set("homepage", ""); } else home.focus(); }))));
  }];
async function draw() {
  bar.style.width = dot.style.left = [18, 50, 82][step] + "%"; body.replaceChildren(await steps[step]!());
  body.append(h("div", { class: "foot" }, step ? button("Back", () => { step--; void draw(); }) : button("Skip setup", finish), button(step === steps.length - 1 ? "Start browsing" : "Next", () => { if (step === steps.length - 1) finish(); else { step++; void draw(); } }, "primary")));
}
show(h("main", { class: "wel" }, h("div", { class: "night" }, sky), line, h("div", { class: "in" }, body))); await draw(); await paint(); addEventListener("resize", () => void paint());

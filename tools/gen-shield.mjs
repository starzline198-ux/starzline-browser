// Compiles EasyList + EasyPrivacy network rules into declarativeNetRequest rules for the built-in Shield.
// usage: node tools/gen-shield.mjs <easylist.txt> <easyprivacy.txt>
// Rules that can't be expressed faithfully are skipped, never approximated.
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
const types = { script: "script", image: "image", stylesheet: "stylesheet", object: "object", xmlhttprequest: "xmlhttprequest", subdocument: "sub_frame", ping: "ping", media: "media", font: "font", websocket: "websocket", other: "other" };
const everything = Object.values(types);
const domains = { block3p: new Set(), blockAll: new Set() }, rules = []; let skipped = 0, version = "";
const isDomain = s => /^[a-z0-9-]+(\.[a-z0-9-]+)+$/.test(s);
for (const file of process.argv.slice(2)) {
  const text = readFileSync(file, "utf8"); version ||= (/! Version: (\d+)/.exec(text) || [])[1];
  for (let line of text.split(/\r?\n/)) {
    if (!line || line[0] === "!" || line[0] === "[" || /#[@?$%]*#/.test(line)) continue;
    const allow = line.startsWith("@@"); if (allow) line = line.slice(2);
    if (line.startsWith("/") && /\/(\$|$)/.test(line) && /[\\^$()|]/.test(line.slice(1))) { skipped++; continue; } // regex
    const cut = line.lastIndexOf("$"); let pat = cut > 0 ? line.slice(0, cut) : line, ok = true;
    const c = {}, inc = [], exc = [];
    for (const o of cut > 0 ? line.slice(cut + 1).split(",") : []) {
      const neg = o[0] === "~", k = neg ? o.slice(1) : o;
      if (k === "third-party" || k === "3p") c.domainType = neg ? "firstParty" : "thirdParty";
      else if (types[k]) (neg ? exc : inc).push(types[k]);
      else if (k.startsWith("domain=")) for (const d of k.slice(7).split("|")) {
        const n = d[0] === "~", h = n ? d.slice(1) : d; if (!isDomain(h)) { ok = false; break; }
        (c[n ? "excludedInitiatorDomains" : "initiatorDomains"] ||= []).push(h);
      }
      else if (k === "match-case") c.isUrlFilterCaseSensitive = true;
      else { ok = false; break; } // popup, document, generichide, csp, redirect, removeparam …
    }
    if (!ok || /[^\x20-\x7e]/.test(pat) || pat.length < 4) { skipped++; continue; }
    const host = /^\|\|([a-z0-9.-]+)\^$/.exec(pat)?.[1];
    if (host && !allow && isDomain(host) && !inc.length && !exc.length && !c.initiatorDomains && !c.excludedInitiatorDomains && c.domainType !== "firstParty") {
      domains[c.domainType ? "block3p" : "blockAll"].add(host); continue;
    }
    if (pat.startsWith("||*")) { skipped++; continue; }
    if (inc.length) c.resourceTypes = [...new Set(inc)]; else c.resourceTypes = everything.filter(t => !exc.includes(t));
    if (pat !== "*") c.urlFilter = pat; else if (!c.initiatorDomains) { skipped++; continue; }
    rules.push({ priority: allow ? 3 : 1, action: { type: allow ? "allow" : "block" }, condition: c });
  }
}
const out = [
  { priority: 1, action: { type: "block" }, condition: { requestDomains: [...domains.blockAll], resourceTypes: everything } },
  { priority: 1, action: { type: "block" }, condition: { requestDomains: [...domains.block3p], domainType: "thirdParty", resourceTypes: everything } },
  ...rules.sort((a, b) => b.priority - a.priority)].slice(0, 29000).map((r, i) => ({ id: i + 1, ...r }));
mkdirSync("src/Starzline/Assets/shield", { recursive: true });
writeFileSync("src/Starzline/Assets/shield/rules.json", JSON.stringify(out));
writeFileSync("src/Starzline/Assets/shield/manifest.json", JSON.stringify({
  manifest_version: 3, name: "Starzline Shield", version: "1.0.0", description: "Blocks ads and trackers. Rules from EasyList and EasyPrivacy (easylist.to), used under CC BY-SA 3.0.",
  permissions: ["declarativeNetRequest"], declarative_net_request: { rule_resources: [{ id: "shield", enabled: true, path: "rules.json" }] },
}, null, 1));
console.log({ listVersion: version, domainsAll: domains.blockAll.size, domains3p: domains.block3p.size, patternRules: rules.length, written: out.length, skipped });

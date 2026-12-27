// Signs updates. The private key stays in your own user folder, never in this project. Whoever has it can send an update to everyone, and without it nobody can, so keep a copy somewhere safe.
//   node tools/update.mjs make                      makes the key, once, and writes its public half for the program
//   node tools/update.mjs sign <setup.exe> <1.2.3>  writes latest.json next to the setup file
import { createHash, createPrivateKey, createPublicKey, generateKeyPairSync, sign, verify } from "node:crypto"; import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs"; import { execFileSync } from "node:child_process"; import { homedir, userInfo } from "node:os"; import { dirname, join } from "node:path"; import { fileURLToPath } from "node:url";
const PUB = join(dirname(fileURLToPath(import.meta.url)), "../src/rust/update-key.pub"), KEY = process.env.STARZLINE_UPDATE_KEY || join(homedir(), "Starzline update key", "update-key.pem");
/** The public half as the program wants it: two numbers of 32 bytes. */
export const half = key => { const j = createPublicKey(key).export({ format: "jwk" }); return Buffer.concat([Buffer.from(j.x, "base64url"), Buffer.from(j.y, "base64url")]); };
export const make = () => generateKeyPairSync("ec", { namedCurve: "P-256" }).privateKey;
export const note = (key, version, setup) => { const release = JSON.stringify({ app: "Starzline Browser", version, size: setup.length, sha256: createHash("sha256").update(setup).digest("hex") }); return JSON.stringify({ release, signature: sign("sha256", Buffer.from(release), { key, dsaEncoding: "ieee-p1363" }).toString("hex") }) + "\n"; };
if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [what, setup, version] = process.argv.slice(2);
  if (what === "make") {
    if (existsSync(KEY)) throw new Error("There is already a key at " + KEY + ". A new one would cut off everyone who has Starzline now."); const key = make(); mkdirSync(dirname(KEY), { recursive: true });
    execFileSync("C:/Windows/System32/icacls.exe", [dirname(KEY), "/inheritance:r", "/grant:r", userInfo().username + ":(OI)(CI)F"], { stdio: "ignore" }); writeFileSync(KEY, key.export({ type: "pkcs8", format: "pem" }), { flag: "wx" }); writeFileSync(PUB, half(key)); console.log("The key is in " + KEY + "\nCopy that file somewhere safe, such as a USB stick. Never share it or put it on GitHub.");
  } else if (what === "sign" && setup && /^\d+\.\d+\.\d+$/.test(version ?? "")) {
    if (!existsSync(KEY)) throw new Error("The signing key isn't at " + KEY); const key = createPrivateKey(readFileSync(KEY)), pub = readFileSync(PUB); if (!half(key).equals(pub)) throw new Error("This key isn't the one built into Starzline, so nobody's copy would accept the update.");
    const text = note(key, version, readFileSync(setup)), n = JSON.parse(text); if (!verify("sha256", Buffer.from(n.release), { key: createPublicKey(key), dsaEncoding: "ieee-p1363" }, Buffer.from(n.signature, "hex"))) throw new Error("The signature didn't check out."); const to = join(dirname(setup), "latest.json"); writeFileSync(to, text); console.log("Signed " + version + ": " + to);
  } else { console.log("node tools/update.mjs make | sign <setup.exe> <1.2.3>"); process.exitCode = 1; }
}

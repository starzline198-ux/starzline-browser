// The night sky, looking south from 35 degrees north at this moment, with the search line as the horizon.
// Longitude is only guessed from the clock's time zone, so nothing asks for your location. Drawn once; nothing moves.
import { figures, stars } from "./skydata.js";

const rad = Math.PI / 180, LAT = 35 * rad;
export function paint(c: HTMLCanvasElement, light: boolean, isPrivate: boolean) {
  const w = c.clientWidth, h = c.clientHeight, k = Math.min(devicePixelRatio, 2); if (!w || !h) return; c.width = w * k; c.height = h * k;
  const g = c.getContext("2d")!; g.scale(k, k); const now = new Date(), days = now.getTime() / 86400000 - 10957.5; // since J2000
  const sidereal = (280.46062 + 360.98564737 * days - now.getTimezoneOffset() / 4) * rad, span = Math.max(75, Math.min(130, w / 11)), unit = w / span / rad;
  const at = (ra: number, dec: number): [number, number] | null => {
    const H = sidereal - ra * rad, d = dec * rad, alt = Math.asin(Math.sin(LAT) * Math.sin(d) + Math.cos(LAT) * Math.cos(d) * Math.cos(H)); if (alt < 0) return null;
    const az = Math.atan2(Math.sin(H), Math.cos(H) * Math.sin(LAT) - Math.tan(d) * Math.cos(LAT)); if (Math.abs(az) > span * rad * .7) return null; // 0 is due south
    const y = h - alt * unit; return y < -40 ? null : [w / 2 + az * unit * Math.cos(alt * .6), y];
  };
  g.strokeStyle = light ? "rgb(64 84 130/.17)" : isPrivate ? "rgb(201 182 255/.15)" : document.documentElement.dataset.theme === "blue" ? "rgb(166 184 230/.15)" : "rgb(210 214 226/.14)"; g.lineWidth = 1; g.beginPath();
  for (const f of figures) for (let i = 2; i < f.length; i += 2) { const a = at(f[i - 2]! / 10, f[i - 1]! / 10), b = at(f[i]! / 10, f[i + 1]! / 10); if (a && b && Math.hypot(a[0] - b[0], a[1] - b[1]) < 260) { g.moveTo(...a); g.lineTo(...b); } }
  g.stroke();
  for (let i = 0; i < stars.length; i += 4) {
    const p = at(stars[i]! / 10, stars[i + 1]! / 10); if (!p) continue; const m = stars[i + 2]! / 10, bv = stars[i + 3]! / 10, r = Math.max(.45, 2.7 - m * .46);
    g.globalAlpha = Math.max(.2, Math.min(1, 1.12 - m * .17)) * Math.min(1, (h - p[1]) / 46 + .12); // dimmer near the horizon, as in life
    g.fillStyle = light ? "#33456F" : bv < 0 ? "#BFD2FF" : bv < .4 ? "#F2F5FF" : bv < .9 ? "#FFF3D8" : bv < 1.4 ? "#FFD9A3" : "#FFB98A"; g.beginPath(); g.arc(p[0], p[1], r, 0, 7); g.fill();
  }
  g.globalAlpha = 1;
}

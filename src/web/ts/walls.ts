/** The wallpapers that come with Starzline. Only the ones listed here are packed into the program. */
export interface Wall { id: string; name: string; pixel: boolean; /** how dark the veil over it is, 0 to 1, so white text stays readable */ veil: number }
export const WALLS: Wall[] = [
  { id: "black", name: "Black horizon", pixel: false, veil: 0 },
  { id: "dunes", name: "Desert caravan", pixel: false, veil: 0.24 },
  { id: "paper", name: "Paper valley", pixel: false, veil: 0 },
  { id: "silk", name: "Rose satin", pixel: false, veil: 0.16 },
  { id: "chart", name: "Star chart", pixel: false, veil: 0 },
  { id: "city", name: "Rainy canal", pixel: true, veil: 0 },
  { id: "lake", name: "Mountain lake", pixel: true, veil: 0.2 },
  { id: "lighthouse", name: "Lighthouse bay", pixel: true, veil: 0 },
  { id: "camp", name: "Forest camp", pixel: true, veil: 0 },
  { id: "isles", name: "Sky islands", pixel: true, veil: 0.25 },
];
export const wallUrl = (w: Wall) => `/walls/${w.id}.${w.pixel ? "png" : "webp"}`;

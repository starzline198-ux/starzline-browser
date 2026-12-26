/** The wallpapers that come with Starzline. Only the ones listed here are packed into the program. */
export interface Wall { id: string; name: string; pixel: boolean; /** how dark the veil over it is, 0 to 1, so white text stays readable */ veil: number }
export const WALLS: Wall[] = [
];
export const wallUrl = (w: Wall) => `/walls/${w.id}.${w.pixel ? "png" : "webp"}`;

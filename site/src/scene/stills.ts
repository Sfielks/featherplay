// The journey's fallback pictures: what the first paint shows, and all there is without WebGL2,
// with reduced motion or when the scene doesn't load. Apart from the scene, so a page can use
// them without pulling it in.
import { grid as tile, stills as set } from "./manifest.json";

export type Still = { src: string };
type Piece = { file: string };

export const named = <Stop extends string>(set: Record<Stop, Piece>) =>
  Object.fromEntries(Object.entries<Piece>(set).map(([stop, { file }]) => [stop, { src: `/scene/${file}` }])) as Record<Stop, Still>;

/** By theme, then by name: a picture for each stop but the last (`work`, the opening, `tray`, `icon`
 *  and `inside`). */
export const stills = { dark: named(set.dark), light: named(set.light) };

/** The fine grid over a cover, as a tile. */
export const grid = /* @__PURE__ */ (() => `/scene/${tile.file}`)();

// The song set a build uses (src/data/song-set.ts, or the SONG_SET environment variable), and
// the files that set owns. Shared by astro.config.mjs, vitest.config.ts and the scripts.
import { readdirSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const root = new URL("../", import.meta.url);
export const setsDir = fileURLToPath(new URL("src/sets/", root));
/** Every set there is: the folders under src/sets/. */
export const allSets = () => readdirSync(setsDir, { withFileTypes: true }).filter((d) => d.isDirectory()).map((d) => d.name);

/** The set to build: SONG_SET if given, else the word in src/data/song-set.ts. */
export function songSetName(env = process.env) {
  const file = readFileSync(new URL("src/data/song-set.ts", root), "utf8");
  const word = file.match(/export const SONG_SET\b[^=]*=\s*"([\w-]+)"/)?.[1];
  const name = env.SONG_SET || word;
  if (!name || !allSets().includes(name)) throw new Error(`No song set "${name}" (src/sets/ has ${allSets().join(", ")})`);
  return name;
}

/** The covers a set's songs use (their names under public/covers/). */
export function setCovers(name) {
  const text = readFileSync(new URL(`src/sets/${name}/songs.ts`, root), "utf8");
  return [...new Set([...text.matchAll(/"\/covers\/([\w.-]+)"/g)].map((m) => m[1]))];
}

/** The folder of a set, for the `@song-set` import alias. */
export const setDir = (name) => fileURLToPath(new URL(`src/sets/${name}`, root));

import { existsSync, readdirSync, rmSync } from "node:fs";
import { defineConfig } from "astro/config";
import { setClips, setCovers, setDir, songSetName } from "./scripts/song-set.mjs";

// The song set the site is built with (src/data/song-set.ts, or SONG_SET): `@song-set/` is its
// folder under src/sets/, and only its covers and clips are left in the build.
const songSet = songSetName();

/** Takes the other sets' covers and clips out of the build: public/covers/ and public/music/
 *  hold every set's. A set without clips (a silent one) ships no music/ folder at all. */
const onlyThisSetsFiles = {
  name: "song-set-files",
  hooks: {
    "astro:build:done": ({ dir }) => {
      for (const [folder, keep] of [
        ["covers/", new Set(setCovers(songSet))],
        ["music/", new Set(setClips(songSet))],
      ]) {
        const at = new URL(folder, dir);
        if (!existsSync(at)) continue;
        for (const f of readdirSync(at)) if (!keep.has(f)) rmSync(new URL(f, at));
        if (!readdirSync(at).length) rmSync(at, { recursive: true });
      }
    },
  },
};

// Static output only: the site is a few files on Cloudflare's static assets.
//
// Every script and stylesheet is a file under /_astro/, never inlined into a page, so the
// Content-Security-Policy in public/_headers allows scripts and style sheets from 'self' alone
// (no hashes to keep in step). tests/csp.spec.ts fails if a page grows an inline one.
export default defineConfig({
  site: "https://featherplay.candygoogy.dev",
  output: "static",
  // SITE_OUT_DIR: scripts/song-sets.mjs builds the other set beside the usual dist/.
  outDir: process.env.SITE_OUT_DIR || "./dist",
  trailingSlash: "ignore",
  build: { inlineStylesheets: "never", format: "file" },
  integrations: [onlyThisSetsFiles],
  vite: {
    resolve: { alias: { "@song-set": setDir(songSet) } },
    build: {
      // Scripts and styles are never inlined (the CSP); other assets keep Vite's default.
      assetsInlineLimit: (file) => (/\.(?:m?js|css)$/.test(file) ? false : undefined),
    },
  },
  devToolbar: { enabled: false },
  compressHTML: true,
});

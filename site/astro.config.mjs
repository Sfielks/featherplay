import { readdirSync, rmSync } from "node:fs";
import { defineConfig } from "astro/config";
import { setCovers, setDir, songSetName } from "./scripts/song-set.mjs";

// The song set the site is built with (src/data/song-set.ts, or SONG_SET): `@song-set/` is its
// folder under src/sets/, and only its covers are left in the build.
const songSet = songSetName();

/** Takes the other sets' covers out of the build: public/covers/ holds every set's. */
const onlyThisSetsCovers = {
  name: "song-set-covers",
  hooks: {
    "astro:build:done": ({ dir }) => {
      const keep = new Set(setCovers(songSet));
      const covers = new URL("covers/", dir);
      for (const f of readdirSync(covers)) if (!keep.has(f)) rmSync(new URL(f, covers));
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
  integrations: [onlyThisSetsCovers],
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

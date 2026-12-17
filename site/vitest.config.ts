import { defineConfig } from "vitest/config";
import { setDir, songSetName } from "./scripts/song-set.mjs";

export default defineConfig({
  // The song set the site is built with (src/data/song-set.ts, or SONG_SET), as astro.config.mjs.
  resolve: { alias: { "@song-set": setDir(songSetName()) } },
  test: {
    include: ["tests/unit/**/*.test.ts"],
    environment: "node",
  },
});

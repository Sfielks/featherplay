// Draws the desk's field into public/img/desk: where its light and its deep lie (the masks of
// src/components/Desk.astro). Each is a few soft bells laid over each other, fitted to the study's designed
// field (within some 1 % of it). `node scripts/desk-field.mjs` after changing them; the pictures are in git.
//
// Pictures, not the same bells as CSS gradients: a mask of gradients is drawn again on every frame in
// WebKit without a GPU (the page at 1440 px took 4 to 7 times as long). And not smaller ones: at 96 px wide each
// step was some 27 px on a large screen and showed as a jagged band on the dark ground. Lossless: a lossy
// file's blocks show, scaled up.
import { mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

// (Astro's own copy: the site has no picture tool of its own.)
const sharp = createRequire(createRequire(import.meta.url).resolve("astro/package.json"))("sharp");
const [W, H] = [192, 108];

// A bell in % of a 16:9 frame: its middle, its reach to either side, how much it covers there.
const lit = [
  [7.4, -14.8, 56.1, 82.7, 0.972],
  [2.5, 79.4, 39.9, 71.8, 0.229],
  [91.8, -11.6, 96.5, 60.2, 0.395],
  [116.3, 100.5, 96.3, 82, 0.448],
  [76.6, 42.5, 197.7, 71.7, 0.171],
];
const deepDark = [
  [31.9, 10.5, 39.5, 34.6, 0.731],
  [49.3, 4.1, 38.6, 88.1, 0.257],
  [68.4, 49.8, 137.3, 138.2, 0.241],
  [37.8, 123.4, 45.7, 128.6, 0.285],
  [17.8, 23.4, 182.1, 52.8, 0.31],
];
const deepLight = [
  [69, 21.2, 37.4, 121.7, 0.261],
  [-30.7, 53.3, 59.9, 58.6, 0.929],
  [9.6, 4, 41.3, 25.5, 0.117],
  [101.2, 36.1, 71.9, 122, 0.61],
  [31.7, 110.2, 140.1, 89.8, 0.769],
  [48.9, -56.8, 31, 119.5, 0.653],
  [37.7, 68.3, 60.7, 75.6, 0.484],
];

/** How far out the bell is cut, in its own standard deviations, and its height at `t` of the way. */
const CUT = 2.6;
const end = Math.exp((-CUT * CUT) / 2);
const height = (t) => (t < 1 ? (Math.exp((-t * t * CUT * CUT) / 2) - end) / (1 - end) : 0);

const out = fileURLToPath(new URL("../public/img/desk/", import.meta.url));
mkdirSync(out, { recursive: true });
for (const [name, bells] of Object.entries({ lit, "deep-dark": deepDark, "deep-light": deepLight })) {
  const grey = Buffer.alloc(W * H);
  for (let j = 0; j < H; j++)
    for (let i = 0; i < W; i++) {
      const left = bells.reduce((l, [x, y, rx, ry, peak]) => l * (1 - peak * height(Math.hypot((((i + 0.5) / W) * 100 - x) / rx, (((j + 0.5) / H) * 100 - y) / ry))), 1);
      grey[j * W + i] = Math.round((1 - left) * 255);
    }
  const { size } = await sharp(grey, { raw: { width: W, height: H, channels: 1 } }).webp({ lossless: true, effort: 6 }).toFile(`${out}${name}.webp`);
  console.log(`${name}.webp`, size);
}

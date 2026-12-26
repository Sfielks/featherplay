// The scene's files: writes public/scene/ and the manifest that names them (src/scene/
// manifest.json) from the design's folder. Run by hand when the design hands over new ones, then
// commit both:
//   node scripts/scene-assets.mjs <the design's folder>
// Each file is copied byte for byte (but for the first paint's stills and the small ones, made here) and carries a hash of its
// content in its name, so browsers keep it for a year (public/_headers) and new ones need no change
// to the code. A file the last manifest named and this one doesn't is removed.
import { createHash } from "node:crypto";
import { createRequire } from "node:module";
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { extname, join } from "node:path";
import { fileURLToPath } from "node:url";

const design = process.argv[2];
if (!design) {
  console.error("Usage: node scripts/scene-assets.mjs <the design's folder>");
  process.exit(2);
}

// ---- where the design keeps each piece ----
// A hand-over is a folder of plain files: project.*, tray.*, cells.bin, grid.svg (the covers' fine
// grid, if there is one) and the stills by name and theme (work-dark.*, tray-light.* and so on,
// whichever there are; poster and phone are the first paint's). The mockup has the
// plates and the cells in its scripts instead, and its stills under other names.
const read = (name) => readFileSync(join(design, name));
/** The base64 strings in one of the design's scripts, as files. */
const packed = (name) =>
  [...read(name).toString("utf8").matchAll(/"(?:data:image\/(\w+);base64,)?([A-Za-z0-9+/]+=*)"/g)].map(([, type = "bin", data]) => ({
    ext: `.${type}`,
    body: Buffer.from(data, "base64"),
  }));
const picture = (name) => ({ ext: extname(name), body: read(name) });

function fromMockup() {
  const [project, tray] = packed("plates.js");
  const [cells] = packed("cells.js");
  // The first two stills are the same in both themes.
  const both = { work: picture("assets/frame-1.webp"), tray: picture("assets/frame-2.webp") };
  const stills = {
    dark: { ...both, icon: picture("assets/frame-3.webp") },
    light: { ...both, icon: picture("assets/frame-light.webp") },
  };
  return { project, tray, cells, stills };
}
function fromHandover() {
  const files = readdirSync(design);
  const plate = (name) => picture(files.find((f) => /\.(?:avif|webp)$/.test(f) && f.startsWith(`${name}.`)));
  const stills = { dark: {}, light: {} };
  for (const f of files) {
    const [, stop, theme] = f.match(/^(\w+)-(dark|light)\.(?:avif|webp)$/) ?? [];
    if (stop) stills[theme][stop] = picture(f);
  }
  const grid = files.includes("grid.svg") ? picture("grid.svg") : null;
  return { project: plate("project"), tray: plate("tray"), cells: picture("cells.bin"), grid, stills };
}
const { project, tray, cells, grid, stills } = existsSync(join(design, "plates.js")) ? fromMockup() : fromHandover();

// The first paint's stills are what every visitor waits for: as AVIF they weigh little over half, and
// at twice their size nobody has told the two apart. (Whatever can show the page reads it: its
// stylesheet's light-dark() is newer than AVIF in every browser.)
const sharp = createRequire(createRequire(import.meta.url).resolve("astro/package.json"))("sharp");
for (const set of Object.values(stills))
  for (const name of ["poster", "phone"])
    if (set[name]?.ext === ".webp") set[name] = { ext: ".avif", body: await sharp(set[name].body).avif({ quality: 52, effort: 7, chromaSubsampling: "4:4:4" }).toBuffer() };

// The page without script has the stops' stills in its markup, in both themes, so they weigh on the
// first load's budget (scripts/budget.mjs): there they are as wide as the first paint's poster.
// (Astro's own image library makes them.)
for (const set of Object.values(stills))
  for (const stop of ["tray", "icon", "inside"])
    if (set[stop]) set[`small-${stop}`] = { ext: ".webp", body: await sharp(set[stop].body).resize(960).webp({ quality: 72, effort: 6 }).toBuffer() };

// ---- the files and the manifest ----
const out = fileURLToPath(new URL("../public/scene/", import.meta.url));
const manifestPath = fileURLToPath(new URL("../src/scene/manifest.json", import.meta.url));

/** A picture's size, from its header (WebP or AVIF). */
function size(body) {
  const kind = body.toString("latin1", 12, 16);
  if (kind === "VP8 ") return { width: body.readUInt16LE(26) & 0x3fff, height: body.readUInt16LE(28) & 0x3fff };
  if (kind === "VP8L") {
    const bits = body.readUInt32LE(21);
    return { width: (bits & 0x3fff) + 1, height: ((bits >> 14) & 0x3fff) + 1 };
  }
  if (kind === "VP8X") return { width: body.readUIntLE(24, 3) + 1, height: body.readUIntLE(27, 3) + 1 };
  const at = body.indexOf("ispe");
  if (at < 0) throw new Error("A picture that is neither WebP nor AVIF");
  return { width: body.readUInt32BE(at + 8), height: body.readUInt32BE(at + 12) };
}

const written = new Map();
function write(name, { ext, body }) {
  const file = `${name}.${createHash("sha256").update(body).digest("hex").slice(0, 8)}${ext}`;
  written.set(file, body);
  return file;
}
const image = (name, piece) => ({ file: write(name, piece), ...size(piece.body) });

const inMarkup = /^(?:poster|phone|hand|small-.*)$/;
const named = (wanted) =>
  Object.fromEntries(
    Object.entries(stills).map(([theme, set]) => [theme, Object.fromEntries(Object.entries(set).filter(([stop]) => wanted(stop)).map(([stop, piece]) => [stop, { file: write(`still-${stop}`, piece) }]))]),
  );

const manifest = {
  project: image("project", project),
  tray: image("tray", tray),
  cells: { file: write("cells", cells) },
  ...(grid && { grid: { file: write("grid", grid) } }),
  // The ones the page's script sets, and the ones in its markup: the script needn't know those.
  stills: named((stop) => !inMarkup.test(stop)),
  markup: named((stop) => inMarkup.test(stop)),
};

let before = [];
try {
  before = [...readFileSync(manifestPath, "utf8").matchAll(/"file": "([^"]+)"/g)].map((m) => m[1]);
} catch {
  // The first run: nothing written yet.
}
mkdirSync(out, { recursive: true });
for (const file of before) if (!written.has(file)) rmSync(join(out, file), { force: true });
for (const [file, body] of written) writeFileSync(join(out, file), body);
writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`);
for (const [file, body] of written) console.log(`${(body.length / 1024).toFixed(1).padStart(8)} KB  ${file}`);

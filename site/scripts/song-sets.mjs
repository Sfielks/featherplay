// Builds every song set (src/sets/<name>/) on its own and checks each build: the weight budget
// (scripts/budget.mjs), that nothing of another set is left in it (no song, artist, release or
// playlist name of another set in any page, script, style or file name), and that a set without
// clips ships no sound: no music/ folder, no Sound switch, no clip path in a script. For the
// film's set, the names a takedown would look for are checked as well. Each build goes to
// node_modules/.song-sets/<name>/, so dist/ (what the tests and a deploy use) stays as it is.
//   pnpm sets            every set
//   pnpm sets free       one set
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { check } from "./budget.mjs";
import { allSets, setClips, setDir } from "./song-set.mjs";

const root = fileURLToPath(new URL("../", import.meta.url));
/** Names a set owns beyond its data's own: the film's set's, as a takedown notice would name them. */
const MORE = { cpk: ["超かぐや姫", "Kaguya", "CPK", "ryo", "supercell", "BUMP", "やなぎなぎ", "Miku"] };

async function namesOf(name) {
  const { set } = await import(pathToFileURL(join(setDir(name), "songs.ts")).href);
  const names = new Set(MORE[name] ?? []);
  for (const s of set.songs) {
    names.add(s.title);
    if (s.album) names.add(s.album.title);
    for (const a of s.artist.split(/, | × | feat\. /)) names.add(a);
    names.add(s.cover.split("/").pop());
  }
  for (const [p] of set.playlists) names.add(p);
  names.add(set.source);
  return [...names];
}

/** Every file under a build, but the helpers it serves (large binaries, not ours). */
function files(dir) {
  return readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((d) => d.isFile())
    .map((d) => join(d.parentPath, d.name))
    .filter((f) => !relative(dir, f).startsWith("helpers"));
}

const asked = process.argv.slice(2);
const sets = asked.length ? asked : allSets();
const names = Object.fromEntries(await Promise.all(allSets().map(async (s) => [s, await namesOf(s)])));
const run = (cmd, args, env = {}) => execFileSync(cmd, args, { cwd: root, stdio: ["ignore", "ignore", "inherit"], env: { ...process.env, ASTRO_TELEMETRY_DISABLED: "1", ...env }, shell: process.platform === "win32" });

run("node", ["scripts/helpers.mjs"]);
let ok = true;
for (const set of sets) {
  const out = join(root, "node_modules", ".song-sets", set);
  run("pnpm", ["exec", "astro", "build"], { SONG_SET: set, SITE_OUT_DIR: out });
  console.log(`${set}: built in ${relative(root, out)}`);
  const budget = check(out + "/");
  for (const l of budget.lines) console.log(`  ${l}`);
  ok &&= budget.ok;
  if (!setClips(set).length) {
    const sound = files(out).filter((f) => {
      const rel = relative(out, f).replaceAll("\\", "/");
      if (rel.startsWith("music/")) return true;
      // A page with the switch, or any page or script naming a clip.
      const text = /\.(html|js)$/.test(f) ? readFileSync(f, "utf8") : "";
      return (/\.html$/.test(f) && /\bdata-sound\b/.test(text)) || /["'`]\/music\//.test(text);
    });
    if (sound.length || existsSync(join(out, "music"))) {
      ok = false;
      console.log(`  FAIL  a silent set ships sound: ${sound.map((f) => relative(out, f)).join(", ") || "music/"}`);
    } else console.log("  PASS  silent: no clips, no Sound switch");
  }
  // Word edges where a name starts or ends with a letter ("ryo" isn't "embryo").
  const others = allSets().filter((s) => s !== set).flatMap((s) => names[s]).filter((n) => !names[set].includes(n));
  const re = new RegExp(others.map((n) => `${/^\w/.test(n) ? "\\b" : ""}${n.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}${/\w$/.test(n) ? "\\b" : ""}`).join("|"), "g");
  const hits = new Map();
  for (const f of files(out)) {
    const rel = relative(out, f).replaceAll("\\", "/");
    const text = /\.(html|css|js|mjs|svg|json|txt|xml|webmanifest)$/.test(f) ? readFileSync(f, "utf8") : "";
    for (const m of `${rel}\n${text}`.matchAll(re)) hits.set(`${rel}: ${m[0]}`, (hits.get(`${rel}: ${m[0]}`) ?? 0) + 1);
  }
  if (hits.size) {
    ok = false;
    console.log(`  FAIL  another set's names in the build:`);
    for (const [k, n] of hits) console.log(`        ${k} (${n}x)`);
  } else console.log(`  PASS  no other set's names (${others.length} checked)`);
}
process.exit(ok ? 0 : 1);

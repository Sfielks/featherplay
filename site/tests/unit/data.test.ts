import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { releases, songs, spaced } from "../../src/data/songs";
import { SONG_SET } from "../../src/data/song-set";
import { set as cpk } from "../../src/sets/cpk/songs";
import { set as free } from "../../src/sets/free/songs";
import { clicksFrom, figures, metrics, timesLess } from "../../src/data/numbers";
import { figureText } from "../../src/data/format";
import { release } from "../../src/data/release";
import { contrast, lyricInks, mix } from "../../src/data/colour";

const publicDir = new URL("../../public/", import.meta.url);
const banned = /youtube|ytm|google/i;

const sets = [
  ["cpk", cpk],
  ["free", free],
] as const;

describe("the song sets (src/sets/)", () => {
  it("the site builds the free set (src/data/song-set.ts), and every set is here", () => {
    expect(SONG_SET).toBe("free");
    expect(songs).toBe(free.songs);
    expect(readdirSync(new URL("../../src/sets/", import.meta.url)).sort()).toEqual(sets.map(([n]) => n).sort());
  });

  it("the film's set: six songs, ray (CPK! Version) first and the original beside it, starting in ray's chorus", () => {
    expect(cpk.songs.map((s) => s.id)).toEqual(["ray", "ray-bump-of-chicken", "melt-10th-anniversary-mix", "world-is-mine", "kimi-no-shiranai-monogatari", "ex-otogibanashi"]);
    expect(cpk.startMs).toBe(81_000);
  });

  it("the free set: the six Creative Commons tracks the site showed before, each credited with its site and licence", () => {
    expect(free.songs.map((s) => s.artist)).toEqual(["Josh Woodward", "Josh Woodward", "Josh Woodward", "DoKashiteru feat. Snowflake", "Scott Buckley", "Scott Buckley"]);
    for (const s of free.songs) {
      const licence = s.credit[1][0];
      expect(typeof licence === "object" && licence.href, s.title).toMatch(/^https:\/\/creativecommons\.org\/licenses\/by\/[34]\.0\/$/);
      expect(free.credits.links?.[s.id]?.length, s.title).toBe(2);
    }
  });

  it("the free set plays each track whole, two encodings under public/music/; the film's set has no sound", () => {
    for (const s of free.songs) {
      expect(s.clip, s.title).toEqual({ opus: `/music/${s.id}.webm`, m4a: `/music/${s.id}.m4a` });
      for (const f of [s.clip!.opus, s.clip!.m4a]) {
        const size = statSync(new URL(f.slice(1), publicDir)).size;
        // Whole songs at about 96 kbps (12 KB a second): the file's size agrees with the song's
        // length, so durationMs belongs to these encodes and not to the old clips.
        const kbps = (size * 8) / s.durationMs;
        expect(kbps, f).toBeGreaterThan(80);
        expect(kbps, f).toBeLessThan(120);
      }
      // Songs, not excerpts.
      expect(s.durationMs, s.title).toBeGreaterThan(150_000);
    }
    // The credits say how the files were made, as CC BY asks of a changed work.
    expect(free.credits.note).toMatch(/whole/);
    expect(free.credits.note).toMatch(/levelled/);
    expect(free.credits.note).toMatch(/transcoded/);
    expect(free.credits.note).not.toMatch(/excerpt|faded|trimmed/);
    expect(cpk.songs.filter((s) => s.clip)).toEqual([]);
    expect(readdirSync(new URL("music/", publicDir)).sort()).toEqual(free.songs.flatMap((s) => [`${s.id}.m4a`, `${s.id}.webm`]).sort());
  });

  it("the free set's lyrics follow each song to its end, and it opens on California Lullabye's second chorus", () => {
    for (const s of free.songs.filter((s) => s.lyrics.length)) {
      // Every sung line is there: the last one comes in the song's last quarter.
      expect(s.lyrics.at(-1)!.atMs, s.title).toBeGreaterThan(s.durationMs * 0.75);
      expect(s.lyrics.length, s.title).toBeGreaterThan(25);
    }
    // The first screen as it was with the clip (which started 109.3 s in, and opened 20.6 s into it).
    expect(free.startMs).toBe(129_900);
    const at = free.songs[0].lyrics.findLast((l) => l.atMs <= free.startMs);
    expect(at?.line).toBe("So let me shake away the cloudy skies");
  });
});

describe.each(sets)("songs (%s)", (name, set) => {
  const songs = set.songs;
  it("has six songs with unique ids, each on a cover of its own (so releases are the songs, and no neighbours share one)", () => {
    expect(songs).toHaveLength(6);
    expect(new Set(songs.map((s) => s.id)).size).toBe(6);
    expect(new Set(songs.map((s) => s.cover)).size).toBe(6);
    expect(spaced(songs)).toEqual(songs);
    expect(spaced([...songs].reverse())).toEqual([...songs].reverse());
  });

  it("every song has ascending lyric times inside its duration", () => {
    for (const s of songs) {
      let last = -1;
      for (const l of s.lyrics) {
        expect(l.atMs, `${s.title}: "${l.line}"`).toBeGreaterThan(last);
        expect(l.atMs, `${s.title}: "${l.line}"`).toBeLessThan(s.durationMs);
        expect(l.line.trim()).not.toBe("");
        last = l.atMs;
      }
    }
  });

  it("starts on the first song, on its lyrics, inside it", () => {
    expect(set.startMs).toBeLessThan(songs[0].durationMs);
    expect(songs[0].lyrics.length).toBeGreaterThan(0);
    expect(songs[0].lyrics[0].atMs).toBeLessThan(set.startMs);
  });

  it("each playlist shows a cover of its own, of one of the set's songs", () => {
    const covers = set.playlists.map(([, id]) => songs.find((s) => s.id === id)?.cover);
    expect(covers.every(Boolean)).toBe(true);
    expect(new Set(covers).size).toBe(covers.length);
  });

  it("every cover colour gives AA contrast under the glow in both themes", () => {
    for (const s of songs) {
      // White text over the colour mixed 60 % into the dark ground...
      expect(contrast("#FFFFFF", mix(s.colour, "#0F0F0F", 0.6)), `${s.title} dark`).toBeGreaterThanOrEqual(4.5);
      // ...and the dark ink over the colour mixed 60 % into white.
      expect(contrast("#0F0F0F", mix(s.colour, "#FFFFFF", 0.6)), `${s.title} light`).toBeGreaterThanOrEqual(4.5);
    }
  });

  it("each cover's colour is its own", () => {
    expect(new Set(songs.map((s) => s.colour.toLowerCase())).size).toBe(songs.length);
  });

  it("every cover is an AVIF in public/covers/, at most 25 KB", () => {
    for (const s of songs) {
      expect(s.cover).toMatch(/^\/covers\/[\w-]+\.avif$/);
      const file = new URL(s.cover.slice(1), publicDir);
      expect(existsSync(file), s.cover).toBe(true);
      expect(statSync(file).size, s.cover).toBeLessThanOrEqual(25 * 1024);
      expect(readFileSync(file).subarray(4, 12).toString("latin1"), s.cover).toBe("ftypavif");
    }
  });

  it('no title, artist, line or text contains "YouTube", "YTM" or "Google"', () => {
    for (const s of songs) {
      expect(s.title).not.toMatch(banned);
      expect(s.artist).not.toMatch(banned);
      for (const l of s.lyrics) expect(`${l.line} ${l.ro ?? ""}`).not.toMatch(banned);
    }
    expect(JSON.stringify(set.credits)).not.toMatch(banned);
  });
});

describe("songs", () => {
  it("every song of the film's set carries a short excerpt of synced Japanese lyrics (7 to 16 lines), each line romanized", () => {
    expect(cpk.songs.filter((s) => s.lyrics.length === 0).map((s) => s.id)).toEqual([]);
    for (const s of cpk.songs.filter((s) => s.lyrics.length > 0)) {
      expect(s.lyricsLang).toBe("ja");
      expect(s.lyrics.length, s.title).toBeGreaterThanOrEqual(7);
      expect(s.lyrics.length, s.title).toBeLessThanOrEqual(16);
      for (const l of s.lyrics) {
        expect(l.line, l.line).toMatch(/[\u3040-\u30ff\u4e00-\u9fff]/);
        // Romanized: Latin letters (macrons allowed), no kana or kanji left in it.
        expect(l.ro, l.line).toMatch(/^[\p{Script=Latin}\p{P}\s'’“”…0-9-]+$/u);
        // The standard kanji, not the look-alike radicals some lyric files carry (⽬ for 目).
        expect(l.line, l.line).not.toMatch(/[\u2e80-\u2fdf]/);
      }
    }
  });

  it("each cover shows once where covers stand side by side", () => {
    expect(releases).toEqual(songs);
  });

  it("rows of cards space the covers; where it can't be done, nothing is lost", () => {
    const same = [songs[0], { ...songs[1], cover: songs[0].cover }];
    expect(spaced(same)).toEqual(same);
  });

  it("public/ holds no raw downloads or unused lyrics", () => {
    const all = readdirSync(publicDir, { recursive: true }).map(String);
    expect(all.filter((f) => /raw|unused|novox|\.mp3$|\.flac$|\.wav$|\.lrc$/i.test(f))).toEqual([]);
  });

  it("public/covers/ holds every set's covers and nothing else (a build keeps only its set's)", () => {
    const used = new Set(sets.flatMap(([, set]) => set.songs.map((s) => s.cover.split("/").pop())));
    expect(readdirSync(new URL("covers/", publicDir)).sort()).toEqual([...used].sort());
  });
});

describe("figures", () => {
  it("covers featherplay, Pear Desktop and YouTube Music in Edge", () => {
    expect(figures.map((f) => f.app)).toEqual(["featherplay", "Pear Desktop", "YouTube Music in Edge"]);
  });

  it("holds featherplay 0.11.0's measurement of 18 December 2026, drawing with the graphics card (clicks 0.8.0's), and the others' of 1 November, nothing provisional", () => {
    const by = Object.fromEntries(figures.map((f) => [f.app, f]));
    expect(by["featherplay"]).toMatchObject({
      version: "0.11.0",
      memoryMB: 51,
      memoryPausedMB: 39,
      cpuPlayingPct: 0.05,
      cpuPausedPct: 0.002,
      processes: { min: 1, max: 1 },
      startToSoundS: 0.177,
      clickToSoundS: 0.026,
      downloadMB: 13.87,
    });
    expect(by["Pear Desktop"]).toMatchObject({
      version: "3.12.0",
      memoryMB: 798,
      memoryPausedMB: 782,
      cpuPlayingPct: 0.17,
      cpuPausedPct: 0.05,
      processes: { min: 6, max: 7 },
      downloadMB: 274,
    });
    expect(by["YouTube Music in Edge"]).toMatchObject({
      version: "156.0.4314.58",
      memoryMB: 988,
      memoryPausedMB: 973,
      cpuPlayingPct: 0.14,
      cpuPausedPct: 0.018,
      processes: { min: 9, max: 11 },
      downloadMB: 0,
    });
    // The two timings are featherplay's alone; everything else is there for all three.
    for (const f of figures) {
      expect(f, f.app).not.toHaveProperty("provisional");
      for (const m of metrics) {
        if (f.app !== "featherplay" && (m === "startToSoundS" || m === "clickToSoundS")) expect(f[m], `${f.app} ${m}`).toBeNull();
        else expect(f[m], `${f.app} ${m}`).not.toBeNull();
      }
    }
  });

  it("every figure points at the files it was measured in, or at none where it wasn't measured", () => {
    for (const f of figures) {
      for (const m of metrics) {
        if (f[m as keyof typeof f] === null) expect(f.sources[m], `${f.app} ${m}`).toBeNull();
        // featherplay's download is the current release's file, not a measurement.
        else if (f.app === "featherplay" && m === "downloadMB") expect(f.sources[m]).toBe("The v0.11.1 release's files");
        else expect(f.sources[m], `${f.app} ${m}`).toMatch(/^measurements\/[^/]*final/);
      }
    }
    expect(figures[0].sources.memoryMB).toMatch(/final-1214b\/csv\/grc-/);
    expect(figures[0].sources.startToSoundS).toMatch(/final-1214b\/csv\/start/);
    // Click to sound wasn't measured again: 0.8.0's clicks, and clicksFrom says so.
    expect(figures[0].sources.clickToSoundS).toMatch(/final-1127b\/csv\/clicks-gpu-/);
    expect(clicksFrom).toEqual({ version: "0.8.0", date: "27 November" });
    expect(figures[2].sources.cpuPlayingPct).toMatch(/edge_final-playing3_/);
  });

  it("featherplay uses less memory and CPU than either", () => {
    const [fp, ...others] = figures;
    for (const o of others) {
      expect(fp.memoryMB).toBeLessThan(o.memoryMB);
      expect(fp.cpuPlayingPct).toBeLessThan(o.cpuPlayingPct);
      expect(fp.cpuPausedPct).toBeLessThan(o.cpuPausedPct);
    }
  });

  it("works out how many times less featherplay uses, from the figures", () => {
    expect(timesLess("memoryMB", "Pear Desktop")).toBe(16);
    expect(timesLess("memoryMB", "YouTube Music in Edge")).toBe(19);
    expect(timesLess("cpuPlayingPct", "Pear Desktop")).toBe(3);
    expect(timesLess("cpuPlayingPct", "YouTube Music in Edge")).toBe(3);
    expect(timesLess("downloadMB", "Pear Desktop")).toBe(20);
  });

  it("reads each figure the way the page shows it", () => {
    const [fp, pear, edge] = figures;
    expect(figureText(fp, "memoryMB")).toBe("51 MB");
    expect(figureText(fp, "cpuPlayingPct")).toBe("0.05%");
    expect(figureText(fp, "cpuPausedPct")).toBe("0.002%");
    expect(figureText(pear, "cpuPausedPct")).toBe("0.05%");
    expect(figureText(fp, "startToSoundS")).toBe("0.18 s");
    expect(figureText(fp, "clickToSoundS")).toBe("0.026 s");
    expect(figureText(pear, "startToSoundS")).toBe("—");
    expect(figureText(edge, "clickToSoundS")).toBe("—");
    expect(figureText(fp, "downloadMB")).toBe("13.87 MB");
    expect(figureText(pear, "downloadMB")).toBe("274 MB");
    expect(figureText(edge, "downloadMB")).toBe("None");
    expect(figureText(fp, "processes")).toBe("1");
    expect(figureText(pear, "processes")).toBe("6 to 7");
    expect(figureText(edge, "processes")).toBe("9 to 11");
  });
});

describe("release", () => {
  it("has a version, a size and a link", () => {
    expect(release.version).toMatch(/^\d+\.\d+\.\d+/);
    expect(release.sizeMB).toBeGreaterThan(0);
    expect(release.url).toMatch(/^https:\/\//);
  });
  it("lists the Linux files release.yml builds, at this version, the x86_64 AppImage first", () => {
    const linux = release.linux!;
    expect(linux.files.map((f) => f.name)).toEqual([
      "featherplay-x86_64.AppImage",
      "featherplay-x86_64.tar.gz",
      "featherplay-aarch64.AppImage",
      "featherplay-aarch64.tar.gz",
      `featherplay_${release.version}_amd64.deb`,
      `featherplay-${release.version}.x86_64.rpm`,
    ]);
    expect(linux.appImage).toBe(linux.files[0]);
    expect(linux.appImageArm).toBe(linux.files[2]);
    // From 0.11.0 the x86_64 packages are linked too.
    expect([linux.deb, linux.rpm]).toEqual([linux.files[4], linux.files[5]]);
    for (const f of linux.files)
      expect(f.url).toBe(`https://github.com/candygoogy/featherplay/releases/download/v${release.version}/${f.name}`);
    expect(linux.page).toBe(`https://github.com/candygoogy/featherplay/releases/tag/v${release.version}`);
  });
});

describe("colour helpers", () => {
  it("gives every song's lyrics panel the app's three levels: playing white, to come 4.5:1, sung 3:1", () => {
    for (const s of songs) {
      const ink = lyricInks(s.colour);
      // As the app's colour::lyric_panel: deep enough for white to keep 8:1.
      expect(contrast("#FFFFFF", ink.ground), s.title).toBeGreaterThanOrEqual(8);
      const next = contrast(ink.next, ink.ground);
      const past = contrast(ink.past, ink.ground);
      expect(next, s.title).toBeGreaterThanOrEqual(4.5);
      expect(next, s.title).toBeLessThan(5.2);
      expect(past, s.title).toBeGreaterThanOrEqual(3);
      expect(past, s.title).toBeLessThan(3.6);
      // Drawn as white at that alpha over the panel.
      for (const [css, drawn] of [[ink.nextCss, ink.next], [ink.pastCss, ink.past]]) {
        const a = Number(css.match(/^rgb\(255 255 255 \/ ([\d.]+)\)$/)![1]);
        expect(mix("#FFFFFF", ink.ground, a), s.title).toBe(drawn);
      }
      // Still the cover's colour: the usual 60 % mix when that's already deep enough.
      if (contrast("#FFFFFF", mix(s.colour, "#0F0F0F", 0.6)) >= 8) expect(ink.ground).toBe(mix(s.colour, "#0F0F0F", 0.6));
    }
  });
  it("measures contrast like WCAG", () => {
    expect(contrast("#FFFFFF", "#000000")).toBeCloseTo(21, 1);
    expect(contrast("#777777", "#FFFFFF")).toBeCloseTo(4.48, 1);
  });
  it("mixes in sRGB like color-mix()", () => {
    expect(mix("#FF0000", "#0000FF", 0.5)).toBe("#800080");
  });
});

import { downloadOptions, heroPicks, linuxPackages } from "../../src/data/release";
describe("the download's options", () => {
  const file = { name: "f", bytes: 10_485_760, sizeMB: 10, url: "https://example.org/" };
  const base = { version: "1.0.0", url: "https://example.org/", sizeMB: 10, linux: null };
  it("recommends the installer when there is one, with the exe beside it", () => {
    const o = downloadOptions({ ...base, installer: file, portable: file });
    expect(o.map((x) => [x.id, x.primary])).toEqual([
      ["installer", true],
      ["portable", false],
    ]);
  });
  it("makes the exe the one button when it's the only file", () => {
    const o = downloadOptions({ ...base, installer: null, portable: file });
    expect(o).toHaveLength(1);
    expect(o[0]).toMatchObject({ id: "portable", primary: true, action: "Download the exe" });
  });
  it("offers the per-user installer and the exe by name, with the v0.11.1 release's sizes and direct links", async () => {
    const { release, sizeLabel } = await import("../../src/data/release");
    expect(release.installer?.name).toBe(`featherplay-setup-${release.version}.exe`);
    expect(release.version).toBe("0.11.1");
    expect(release.installer?.bytes).toBe(14_541_905);
    expect(release.portable?.bytes).toBe(42_518_528);
    expect(release.installer?.url).toBe(
      "https://github.com/candygoogy/featherplay/releases/download/v0.11.1/featherplay-setup-0.11.1.exe",
    );
    expect(release.portable?.url).toBe("https://github.com/candygoogy/featherplay/releases/download/v0.11.1/featherplay.exe");
    // MB as Windows counts them (1,048,576 bytes).
    expect(release.installer && sizeLabel(release.installer)).toBe("13.87 MB");
    expect(release.portable && sizeLabel(release.portable)).toBe("40.55 MB");
    // Search engines get the first size that's known: the installer's.
    expect(release.sizeMB).toBe(13.87);
  });
  it("shows a dash for a file not measured yet", async () => {
    const { sizeLabel } = await import("../../src/data/release");
    expect(sizeLabel({ name: "f", bytes: null, sizeMB: null, url: "https://example.org/" })).toBe("\u2013");
  });
  it("the comparison's download figure is the installer's size, read from the release", async () => {
    const { release } = await import("../../src/data/release");
    expect(figures[0].downloadMB).toBe(release.installer!.sizeMB);
  });
  it("the first screen's Download: the installer on Windows, each machine's AppImage on Linux, each naming the other system", () => {
    const linux = { appImage: { ...file, name: "x64" }, appImageArm: { ...file, name: "arm" }, files: [], page: "https://example.org/", deb: null, rpm: null };
    const picks = heroPicks({ ...base, installer: { ...file, name: "setup" }, portable: file, linux });
    expect(picks.map((p) => [p.os, p.file.name, p.also])).toEqual([
      ["windows", "setup", "Linux"],
      ["linux", "x64", "Windows"],
      ["linux-arm", "arm", "Windows"],
    ]);
    // No aarch64 build: an Arm machine goes to the section; no Linux build: Windows alone.
    expect(heroPicks({ ...base, installer: null, portable: file, linux: { ...linux, appImageArm: null } }).map((p) => p.os)).toEqual(["windows", "linux"]);
    expect(heroPicks({ ...base, installer: null, portable: file })).toEqual([{ os: "windows", file, also: null }]);
  });
  it("the Linux row's packages: the .deb for Ubuntu and Debian, then the .rpm for Fedora, those the release has", () => {
    const linux = { appImage: file, appImageArm: null, files: [], page: "https://example.org/", deb: null, rpm: null };
    expect(linuxPackages(linux)).toEqual([]);
    const deb = { ...file, name: "featherplay_1.0.0_amd64.deb" };
    const rpm = { ...file, name: "featherplay-1.0.0.x86_64.rpm" };
    expect(linuxPackages({ ...linux, deb, rpm }).map((p) => [p.label, p.systems, p.file.name])).toEqual([
      [".deb", "Ubuntu and Debian", "featherplay_1.0.0_amd64.deb"],
      [".rpm", "Fedora", "featherplay-1.0.0.x86_64.rpm"],
    ]);
    expect(linuxPackages({ ...linux, rpm }).map((p) => p.label)).toEqual([".rpm"]);
  });
  it("can offer the installer alone", () => {
    expect(downloadOptions({ ...base, installer: file, portable: null }).map((x) => x.id)).toEqual(["installer"]);
  });
});

describe("what featherplay leaves out", () => {
  it("ties Pear's entries to Chromium, Electron or video, and the groups add up", async () => {
    const { installFolders, leftOutTotals } = await import("../../src/data/numbers");
    const by = (n: string) => installFolders.pear.entries.find((e) => e.name === n)!;
    expect(by("chrome_100_percent.pak").group).toBe("chromium");
    expect(by("libGLESv2.dll").group).toBe("chromium");
    expect(by("resources").group).toBe("electron");
    expect(by("LICENSE.electron.txt").group).toBe("electron");
    expect(by("ffmpeg.dll").group).toBe("video");
    expect(by("vk_swiftshader.dll").group).toBe("video");
    expect(by("Uninstall YouTube Music.exe").group).toBeUndefined();
    const sum = (["chromium", "electron", "video"] as const).reduce((n, g) => n + leftOutTotals(g).bytes, 0);
    expect(sum + by("Uninstall YouTube Music.exe").bytes).toBe(installFolders.pear.bytes);
  });
});

describe.each(sets)("Now playing's fields (src/sets/%s/fields.css, scripts/fields.mjs)", (name, { songs }) => {
  const css = readFileSync(new URL(`../../src/sets/${name}/fields.css`, import.meta.url), "utf8");
  const rule = (id: string) => {
    const body = css.split(`[data-song="${id}"] {`)[1]?.split("}")[0] ?? "";
    return Object.fromEntries([...body.matchAll(/--(f[dl]-[a-z0-9]+): (#[0-9a-f]{6})/g)].map((m) => [m[1], m[2]]));
  };
  it("has every song's, and its lyrics' inks keep the app's floors on each band, both themes", () => {
    for (const s of songs) {
      const f = rule(s.id);
      for (const t of ["fd", "fl"]) {
        for (const band of ["top", "mid", "low"]) {
          const ground = f[`${t}-${band}`];
          expect(ground, `${s.id} ${t}-${band}`).toMatch(/^#/);
          expect(contrast(f[`${t}-ink1`], ground), `${s.id} ${t} playing on ${band}`).toBeGreaterThanOrEqual(7);
          expect(contrast(f[`${t}-ink2`], ground), `${s.id} ${t} to come on ${band}`).toBeGreaterThanOrEqual(4.5);
          expect(contrast(f[`${t}-ink3`], ground), `${s.id} ${t} sung on ${band}`).toBeGreaterThanOrEqual(3);
        }
      }
    }
  });
  it("keeps Home's card readable: its colour has the app's floor, and its text keeps AA from the art's edge on", () => {
    // replica.css .band: the field's slice from 37 % to 63 % down, the card's colour (--f?-band,
    // the field's mean held to its floor) over it at 49 % where the text starts (28 px past the
    // art's edge) and whole from 476 px. Text white or #FFFFFFBF (dark), the first ink or
    // #000000B3 (light); a hovered line is white 8 % or black 5 % over it.
    const themes = [
      ["fd", "#ffffff", "#ffffff", 0xbf / 255, 0x14 / 255],
      ["fl", "", "#000000", 0xb3 / 255, 0x0d / 255],
    ] as const;
    for (const s of songs) {
      const f = rule(s.id);
      for (const [t, first, second, alpha, hover] of themes) {
        const band = f[`${t}-band`];
        expect(band, `${s.id} ${t}-band`).toMatch(/^#/);
        // A step above the Shortcut tiles (#212121 dark, #F2F2F2 light): lighter in dark, and
        // never the tiles' grey in light.
        expect(t === "fd" ? contrast(band, "#000000") > contrast("#212121", "#000000") : band !== "#f2f2f2", `${s.id} ${t} floor`).toBe(true);
        const ink1 = first || f["fl-ink1"];
        const stop = (b: string, share: number) => mix(f[`${t}-mid`], f[`${t}-${b}`], share);
        for (const field of [stop("top", 0.67), stop("mid", 1), stop("low", 0.82)]) {
          for (const ground of [mix(band, field, 0.49), band]) {
            const ink2 = mix(second, ground, alpha);
            const at = `${s.id} ${t} on ${ground}`;
            expect(contrast(ink1, ground), at).toBeGreaterThanOrEqual(7);
            expect(contrast(ink2, ground), at).toBeGreaterThanOrEqual(4.5);
            const hovered = mix(second, ground, hover);
            expect(contrast(mix(second, hovered, alpha), hovered), `${at}, hovered`).toBeGreaterThanOrEqual(4.5);
          }
        }
      }
    }
  });
  // replica.css's frosted glass on Now playing (theme.slint glass-bar-now, glass-sheet-now,
  // glass-bar-tint): a veil over the field, then the accent's tint over that. The accent is the
  // song's hue at OKLCH lightness 0.70 (dark) or 0.50 (light), its chroma the song's x 1.1
  // kept to 0.035-0.13.
  const glass = [
    ["fd", "#121216", 0x66 / 255, 0x6b / 255, 0.7, 0.22],
    ["fl", "#ffffff", 0x7a / 255, 0x80 / 255, 0.5, 0.14],
  ] as const;
  const lin = (v: number) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  const gam = (v: number) => (v <= 0.0031308 ? v * 12.92 : 1.055 * v ** (1 / 2.4) - 0.055);
  /** The replica's --accent for a song colour, in one theme (clipped to sRGB). */
  const accent = (hex: string, l: number) => {
    const [r, g, b] = [1, 3, 5].map((i) => lin(parseInt(hex.slice(i, i + 2), 16) / 255));
    const [x, y, z] = [
      Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b),
      Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b),
      Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b),
    ];
    const a = 1.9779984951 * x - 2.428592205 * y + 0.4505937099 * z;
    const bb = 0.0259040371 * x + 0.7827717662 * y - 0.808675766 * z;
    const c = Math.min(0.13, Math.max(0.035, Math.hypot(a, bb) * 1.1));
    const h = Math.atan2(bb, a);
    const [A, B] = [c * Math.cos(h), c * Math.sin(h)];
    const [p, q, w] = [(l + 0.3963377774 * A + 0.2158037573 * B) ** 3, (l - 0.1055613458 * A - 0.0638541728 * B) ** 3, (l - 0.0894841775 * A - 1.291485548 * B) ** 3];
    const rgb = [
      4.0767416621 * p - 3.3077115913 * q + 0.2309699292 * w,
      -1.2684380046 * p + 2.6097574011 * q - 0.3413193965 * w,
      -0.0041960863 * p - 0.7034186147 * q + 1.707614701 * w,
    ];
    return "#" + rgb.map((v) => Math.round(Math.min(1, Math.max(0, gam(v))) * 255).toString(16).padStart(2, "0")).join("");
  };
  /** The field at `y` (0 the window's top, 1 its foot), as replica.css paints it: three bands,
   *  the mid one 55 % down. */
  /** --g-ink2: the field's second ink, on dark halfway to the first. */
  const ink2 = (f: Record<string, string>, t: string) => (t === "fd" ? mix(f["fd-ink2"], f["fd-ink1"], 0.5) : f["fl-ink2"]);
  const fieldAt = (f: Record<string, string>, t: string, y: number) =>
    y <= 0.55 ? mix(f[`${t}-top`], f[`${t}-mid`], 1 - y / 0.55) : mix(f[`${t}-mid`], f[`${t}-low`], 1 - (y - 0.55) / 0.45);
  it("keeps the frosted player bar on Now playing's field readable: text 4.5 hovered or not, icons 3 pressed", () => {
    // replica.css .bar on Now playing: the field's foot under a bar 10 px from the foot of a
    // window 600 to 852 px tall (from 0.8 down). The title in the theme's first ink, the
    // artist, times and icons the field's second; hovered and pressed are the theme's overlays.
    const overlays = { fd: ["#ffffff", 0x17 / 255, 0x33 / 255], fl: ["#000000", 0x12 / 255, 0x2b / 255] } as const;
    for (const s of songs) {
      const f = rule(s.id);
      for (const [t, veil, bar, , l, tint] of glass) {
        const [over, hover, press] = overlays[t];
        const title = t === "fd" ? "#ffffff" : "#0f0f0f";
        const tone = accent(s.colour, l);
        for (let y = 0.8; y <= 1.0001; y += 0.02) {
          const ground = mix(tone, mix(veil, fieldAt(f, t, y), bar), tint);
          const at = `${s.id} ${t} on ${ground}`;
          for (const [ink, what] of [
            [title, "title"],
            [ink2(f, t), "artist and times"],
          ]) {
            expect(contrast(ink, ground), `${at}: ${what}`).toBeGreaterThanOrEqual(4.5);
            expect(contrast(ink, mix(over, ground, hover)), `${at}: ${what}, hovered`).toBeGreaterThanOrEqual(4.5);
            expect(contrast(ink, mix(over, ground, press)), `${at}: ${what} as an icon, pressed`).toBeGreaterThanOrEqual(3);
          }
        }
      }
    }
  });
  it("keeps the frosted player bar off Now playing readable on the window's grounds: text 4.5", () => {
    // replica.css .bar off Now playing: glass-bar over the page's ground, the sidebar or the Up
    // next panel (what lies behind it there; blurred, those are what it averages to), then the
    // tint. The theme's inks; the rails the third.
    const bars = [
      ["fd", "#141418", 0x9e / 255, ["#0f0f0f", "#030303", "#181818"], 0.7, 0.22, ["#ffffff", "#aaaaaa"], "#909090"],
      ["fl", "#f9f9fb", 0xad / 255, ["#ffffff", "#f7f7f7"], 0.5, 0.14, ["#0f0f0f", "#606060"], "#6b6b6b"],
    ] as const;
    for (const s of songs) {
      for (const [t, base, alpha, grounds, l, tint, inks, rail] of bars) {
        for (const under of grounds) {
          const ground = mix(accent(s.colour, l), mix(base, under, alpha), tint);
          for (const ink of inks) expect(contrast(ink, ground), `${s.id} ${t} ${ink} on ${ground}`).toBeGreaterThanOrEqual(4.5);
          expect(contrast(rail, ground), `${s.id} ${t} rails on ${ground}`).toBeGreaterThanOrEqual(3);
        }
      }
    }
  });
  it("keeps Now playing's frosted Up next card readable: its two inks 4.5 on a row, hovered and playing", () => {
    // replica.css .queue on Now playing: the field from under the title bar's row to above the
    // bar, under the card's veil and tint. A hovered row is --f-hover over it, the playing row
    // --playing-row under that.
    const overlays = { fd: ["#ffffff", 0x1f / 255, 0x0f / 255], fl: ["#000000", 0x12 / 255, 0x0a / 255] } as const;
    for (const s of songs) {
      const f = rule(s.id);
      for (const [t, veil, , sheet, l, tint] of glass) {
        const [over, hover, playing] = overlays[t];
        const title = t === "fd" ? "#ffffff" : "#0f0f0f";
        const tone = accent(s.colour, l);
        for (let y = 0.05; y <= 0.9; y += 0.05) {
          const ground = mix(tone, mix(veil, fieldAt(f, t, y), sheet), tint);
          const at = `${s.id} ${t} on ${ground}`;
          for (const ink of [title, ink2(f, t)]) {
            expect(contrast(ink, ground), at).toBeGreaterThanOrEqual(4.5);
            expect(contrast(ink, mix(over, ground, hover)), `${at}, hovered`).toBeGreaterThanOrEqual(4.5);
            expect(contrast(ink, mix(over, mix(over, ground, playing), hover)), `${at}, playing and hovered`).toBeGreaterThanOrEqual(4.5);
          }
        }
      }
    }
  });
});

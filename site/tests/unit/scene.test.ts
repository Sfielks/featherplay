import { readFileSync, readdirSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { songs } from "../../src/data/songs";
import { beyond, camera, ease, mix, stops } from "../../src/scene/camera";
import { readCells } from "../../src/scene/field";
import manifest from "../../src/scene/manifest.json";
import { bufferSize } from "../../src/scene/renderer";
import { stills } from "../../src/scene/stills";
import { lights } from "../../src/sets/free/scene";

const folder = new URL("../../public/scene/", import.meta.url);
const packed = readFileSync(new URL(manifest.cells.file, folder));
const cells = readCells(new Uint8Array(packed).buffer);

/** How far the icon's pixels stay from the edge of a `w` by `h` frame at `t`, in CSS px: every
 *  column's foot and moving top, at its widest, placed as field.ts's vertex shader does. */
function margin(t: number, w: number, h: number) {
  const { right, up, back, eye, origin, lens, dive } = camera(t, w, h);
  let least = Infinity;
  for (let i = 0; i < cells.length; i += 4) {
    const [x, y, tall] = cells.subarray(i, i + 3);
    const delay = 0.081 * y + 0.057 * Math.sin(x * 2.7 + y);
    const top = mix(0.002, tall, ease(0.323 - delay, 0.936 - delay, dive));
    for (const dx of [-0.055, 0.055]) for (const dy of [-0.055, 0.055]) for (const z of [0, top]) {
      const d = [x + dx - eye[0], y + dy - eye[1], z - eye[2]];
      const along = (v: number[]) => d[0] * v[0] + d[1] * v[1] + d[2] * v[2];
      const k = lens / 36 / -along(back);
      const px = (origin[0] + along(right) * k) * w;
      const py = (origin[1] + along(up) * k * (w / h)) * h;
      least = Math.min(least, px, w - px, py, h - py);
    }
  }
  return least;
}

describe("the scene's camera", () => {
  it("draws the stage's part of a wider canvas exactly as the stage would be alone", () => {
    for (const t of stops) {
      const [alone, wider] = [camera(t, 750, 390), beyond(t, 844, 390, { left: 47, stage: 750 })];
      expect(wider.origin[0] * 844 - 47).toBeCloseTo(alone.origin[0] * 750, 6);
      expect(wider.origin[1]).toBe(alone.origin[1]);
      // As many px to a degree: the lens is for the frame's whole width.
      expect(wider.lens * 844).toBeCloseTo(alone.lens * 750, 6);
      expect(wider.eye).toEqual(alone.eye);
    }
  });

  // The design's own measurements, taken in windows whose 11 px scrollbar came off the frame.
  it.each([
    [1600, 900, 69.1],
    [2560, 1270, 61.7],
    [390, 844, 33.5],
    [360, 740, 30.8],
  ])("keeps the whole icon in a %i x %i frame from the tray to above it", (w, h, clearance) => {
    let least = Infinity;
    for (let t = stops[1]; t <= stops[2]; t += 0.001) least = Math.min(least, margin(t, w - 11, h));
    // (Between the two the camera goes on closing in, which takes under a pixel more.)
    expect(Math.abs(least - clearance)).toBeLessThan(1);
  });

  // The opening's still is one picture laid under every such window (journey.css, --picture-at): the
  // icon at one place in all of them, and everything round it as large as the frame's shorter side has it.
  it("opens on one picture in every frame wider than it is high, longer ones and higher ones cut from it", () => {
    const places = (w: number, h: number) => {
      const { right, up, back, eye, origin, lens } = camera(0, w, h);
      const unit = Math.min(w, h * 1.905);
      return [[0, 0, 0], [-9, 4, 0], [6, -5, 0], [-20, 12, 0], [3, 8, 1]].flatMap((p) => {
        const d = p.map((v, i) => v - eye[i]);
        const along = (v: number[]) => d[0] * v[0] + d[1] * v[1] + d[2] * v[2];
        const k = lens / 36 / -along(back);
        return [((origin[0] + along(right) * k - 0.971) * w) / unit, ((1 - origin[1] - 0.655) * h - along(up) * k * w) / unit];
      });
    };
    const first = places(1600, 900);
    for (const [w, h] of [[1280, 720], [1440, 900], [1920, 1200], [2560, 1270], [3440, 1440], [3440, 1310], [1280, 1024], [1280, 1270], [900, 800]])
      places(w, h).forEach((v, i) => expect(v, `${w}x${h}, ${i}`).toBeCloseTo(first[i], 4));
  });

  it("finishes each leg of the journey at its stop, and is still there", () => {
    const legs = stops.map((t) => {
      const { approach, dive, inside, land } = camera(t, 1600, 900);
      return [approach, dive, inside, land];
    });
    expect(legs).toEqual([[0, 0, 0, 0], [1, 0, 0, 0], [1, 1, 0, 0], [1, 1, 1, 0], [1, 1, 1, 1]]);
  });

  // 40 px of a scroll in the journey's 8,120 (journey.css), a trackpad's smallest push. Its last leg
  // is the page's own: the picture has given way to the landing by then (journey.spec.ts).
  it("goes on closing in all the way, through the stops too, and never turns back", () => {
    for (const [w, h] of [[1440, 900], [2560, 1270], [390, 844]]) {
      const wide = (t: number) => {
        const { eye, back, lens } = camera(t, w, h);
        return (36 / lens) * (eye[0] * back[0] + eye[1] * back[1] + eye[2] * back[2]);
      };
      const round = (t: number) => Math.atan2(camera(t, w, h).right[1], camera(t, w, h).right[0]);
      for (let t = 0; t < 0.872; t += 40 / 8120) {
        const next = t + 40 / 8120;
        expect(wide(next) / wide(t), `${w}x${h} at ${t}`).toBeLessThan(0.998);
        if (stops.some((s) => Math.abs(s - t) < 0.015)) expect(Math.abs(round(next) - round(t))).toBeGreaterThan(0.001);
      }
    }
  });
});

describe("the canvas's pixels", () => {
  it("are sharper than the screen's on a desktop, twice on a phone, and capped", () => {
    expect(bufferSize(1600, 900, 1)).toEqual([2112, 1188]);
    // Half its sides where the machine can't draw all of it in time (pace.ts).
    expect(bufferSize(1600, 900, 1, 0.5)).toEqual([1056, 594]);
    expect(bufferSize(390, 844, 3)).toEqual([780, 1688]);
    const [w, h] = bufferSize(3840, 2160, 2);
    expect(w * h).toBeLessThan(4.41e6);
  });
});

describe("the scene's files (scripts/scene-assets.mjs)", () => {
  it("public/scene/ holds what the manifest names and nothing else: a build ships the folder whole", () => {
    const { stills: pictures, markup, ...pieces } = manifest;
    const named = [...Object.values(pieces), ...[pictures, markup].flatMap((sets) => Object.values(sets).flatMap((set) => Object.values(set)))].map((p) => p.file);
    expect(readdirSync(folder).sort()).toEqual([...new Set(named)].sort());
  });
  it("has a still for each of the first three stops in both themes", () => {
    for (const set of [stills.dark, stills.light]) for (const stop of ["work", "tray", "icon"] as const) expect(set[stop].src).toMatch(/^\/scene\/still-/);
  });
  // (journey.css lays it by this shape: --picture-at.)
  it("has the opening whole, 1.417 times as wide as it is high, for windows of any shape", () => {
    for (const theme of ["dark", "light"] as const) {
      const poster = readFileSync(new URL(manifest.markup[theme].poster.file, folder));
      const at = poster.indexOf("ispe");
      expect(poster.readUInt32BE(at + 8) / poster.readUInt32BE(at + 12)).toBeCloseTo(1.417, 3);
      const work = readFileSync(new URL(stills[theme].work.src.split("/").pop()!, folder));
      expect(work.toString("latin1", 12, 16)).toBe("VP8 ");
      expect((work.readUInt16LE(26) & 0x3fff) / (work.readUInt16LE(28) & 0x3fff)).toBeCloseTo(1.417, 3);
    }
  });
  it("packs the icon's 750 pixels, each a height and one of four inks", () => {
    expect(cells.length).toBe(750 * 4);
    for (let i = 0; i < cells.length; i += 4) {
      expect(cells[i + 2]).toBeGreaterThan(0);
      expect(cells[i + 2]).toBeLessThan(1);
      expect([0, 1, 2, 3]).toContain(cells[i + 3]);
    }
  });
});

it("every song of the set lights the scene, within the six covers it can hold", () => {
  expect(songs.length).toBeLessThanOrEqual(6);
  expect(Object.keys(lights).sort()).toEqual(songs.map((s) => s.id).sort());
  for (const { dye, glaze } of Object.values(lights)) for (const c of [dye, glaze]) expect(c).toMatch(/^#[0-9a-f]{6}$/);
});

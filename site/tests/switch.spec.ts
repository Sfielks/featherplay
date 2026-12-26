import { expect, test, type Page } from "@playwright/test";
import { songs } from "../src/data/songs";
import { laidOut, wears } from "./helpers";

// The three switches of the lyric options (Lyrics.astro): the app's new one in shape and
// movement, the song's colour in it while it's on.
test.use({ viewport: { width: 1440, height: 900 } });

const sec = (page: Page) => page.locator("#lyrics");
const glow = (page: Page) => sec(page).getByRole("switch", { name: "Lyrics glow and depth" });

async function open(page: Page) {
  await page.route("**/music/**", (r) => r.abort());
  await page.goto("/");
  await laidOut(page);
  await sec(page).scrollIntoViewIfNeeded();
  await page.waitForTimeout(300);
}

test("the colour comes and the knob's front edge goes first, by transitions alone, and a second press half-way turns back from there", async ({ page }) => {
  await open(page);
  const r = await glow(page).evaluate((sw: HTMLElement) => {
    const row = sw.closest<HTMLElement>(".lo-row")!;
    /** The knob's two edges (from the track's), and what the colour covers. */
    const at = () => {
      const cs = getComputedStyle(sw.querySelector(".knob")!);
      return { left: parseFloat(cs.getPropertyValue("--k-left")), right: parseFloat(cs.getPropertyValue("--k-right")), colour: getComputedStyle(sw.querySelector(".well")!, "::before").clipPath };
    };
    const size = () => [sw, row].map((e) => [e.offsetLeft, e.offsetTop, e.offsetWidth, e.offsetHeight].join()).join(" ");
    const running = () => sw.getAnimations({ subtree: true }) as CSSTransition[];
    const sizes = [size()];
    const on = at();
    sw.click();
    const parts = running().map((a) => a.transitionProperty);
    const longest = Math.max(...running().map((a) => Number(a.effect!.getComputedTiming().endTime)));
    for (const a of running()) (a.pause(), (a.currentTime = 45));
    const half = at();
    const told = sw.getAttribute("aria-checked");
    sizes.push(size());
    sw.click();
    for (const a of running()) (a.pause(), (a.currentTime = 0));
    const turned = at();
    for (const a of running()) a.finish();
    sizes.push(size());
    return { on, parts, longest, half, told, turned, end: at(), back: sw.getAttribute("aria-checked"), left: running().length, sizes, w: sw.offsetWidth };
  });
  const long = (k: { left: number; right: number }) => r.w - k.left - k.right;
  expect([...new Set(r.parts)].sort()).toEqual(["--k-left", "--k-right", "clip-path", "opacity"]);
  expect(r.longest).toBeLessThanOrEqual(185);
  expect(r.told).toBe("false");
  // On its way back to the left: the left edge ahead, the knob longer, the colour going.
  expect(long(r.on)).toBeCloseTo(22, 1);
  expect(long(r.half)).toBeGreaterThan(24);
  expect(r.half.left).toBeLessThan(r.on.left - 1);
  expect(r.half.colour).not.toBe(r.on.colour);
  // Turned back from the very place, and home again.
  expect(r.turned.left).toBeCloseTo(r.half.left, 1);
  expect(r.turned.right).toBeCloseTo(r.half.right, 1);
  expect(r.turned.colour).toBe(r.half.colour);
  expect(r.end).toEqual(r.on);
  expect(r.back).toBe("true");
  // At rest nothing runs, and nothing around it moved.
  expect(r.left).toBe(0);
  expect(new Set(r.sizes).size).toBe(1);
});

test("held, the knob reaches 4 px towards the other side", async ({ page }) => {
  await open(page);
  const edges = () => glow(page).evaluate((sw) => ["--k-left", "--k-right"].map((k) => parseFloat(getComputedStyle(sw.querySelector(".knob")!).getPropertyValue(k))));
  expect(await edges()).toEqual([17, 3]);
  await glow(page).hover();
  await page.mouse.down();
  await expect.poll(edges).toEqual([13, 3]);
  await page.mouse.up();
  await expect.poll(edges).toEqual([3, 17]);
  await page.mouse.down();
  await expect.poll(edges).toEqual([3, 13]);
  await page.mouse.up();
});

test("with reduced motion a switch is on or off at once", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await open(page);
  expect(await glow(page).evaluate((sw: HTMLElement) => (sw.click(), sw.getAnimations({ subtree: true }).length))).toBe(0);
  await expect(glow(page)).toHaveAttribute("aria-checked", "false");
});

for (const theme of ["dark", "light"] as const) {
  for (const [where, viewport] of [["a desktop", { width: 1440, height: 900 }], ["a phone", { width: 390, height: 844 }]] as const) {
    test.describe(`${theme}, on ${where}`, () => {
      test.use({ viewport, colorScheme: theme, deviceScaleFactor: 3, ...(where === "a phone" ? { hasTouch: true, isMobile: true } : {}) });
      test("the knob, the song's colour and the empty track's outline are at 3 to 1 for every song, and on is never off in grey", async ({ page }) => {
        // Six songs, each with its own fade and two pictures.
        test.setTimeout(90_000);
        await open(page);
        const found: string[] = [];
        for (const song of songs) {
          await page.evaluate((id) => document.querySelector<HTMLElement>(`#fly-song [data-song="${id}"]`)!.click(), song.id);
          await sec(page).locator("[data-lyr-opts]").evaluate((e) => e.scrollIntoView({ block: "center", behavior: "instant" }));
          await wears(page, song.colour);
          const r = await switchContrasts(page);
          test.info().annotations.push({ type: song.id, description: JSON.stringify(r) });
          for (const [what, ratio] of Object.entries(r)) if (!(ratio >= 3)) found.push(`${song.id}, ${what}: ${ratio}`);
        }
        expect(found).toEqual([]);
      });
    });
  }
}

/** The least contrast of each part of the switches against what lies beside it, read from their
 *  pixels: Lyrics glow (on) and Desktop lyrics (off). */
async function switchContrasts(page: Page) {
  const shots = [];
  for (const which of ["[data-lo-glow]", "[data-lo-desk]"]) {
    const box = await page.locator(which).evaluate((sw) => {
      const w = sw.querySelector(".well")!.getBoundingClientRect();
      const cs = getComputedStyle(sw.querySelector(".knob")!);
      const [left, right] = ["--k-left", "--k-right"].map((k) => parseFloat(cs.getPropertyValue(k)));
      const inset = Math.min(left, right);
      const b = new DOMRect(w.x + left, w.y + inset, w.width - left - right, w.height - 2 * inset);
      const from = { x: Math.floor(w.x) - 8, y: Math.floor(w.y) - 7 };
      const part = (r: DOMRect) => ({ x: r.x - from.x, y: r.y - from.y, w: r.width, h: r.height });
      return { clip: { ...from, width: Math.ceil(w.width) + 10, height: Math.ceil(w.height) + 15 }, well: part(w), knob: part(b) };
    });
    shots.push({ ...box, png: (await page.screenshot({ clip: box.clip })).toString("base64") });
  }
  const blank = await page.context().newPage();
  const r = await blank.evaluate(async (shots) => {
    type Part = { x: number; y: number; w: number; h: number };
    const f = (v: number) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
    /** How far a point lies outside a pill (inside: below 0). */
    const off = (x: number, y: number, p: Part) => {
      const r = p.h / 2;
      return Math.hypot(x - Math.min(p.x + p.w - r, Math.max(p.x + r, x)), y - p.y - r) - r;
    };
    const parts = [];
    for (const { png, clip, well, knob } of shots) {
      const img = new Image();
      img.src = "data:image/png;base64," + png;
      await img.decode();
      const c = Object.assign(document.createElement("canvas"), { width: img.width, height: img.height });
      const g = c.getContext("2d")!;
      g.drawImage(img, 0, 0);
      const d = g.getImageData(0, 0, c.width, c.height).data;
      const k = img.width / clip.width;
      const of = { page: [] as number[], edge: [] as number[], fill: [] as number[], clear: [] as number[], rim: [] as number[], knob: [] as number[] };
      const [line, rim]: number[][][] = [[], []];
      for (let j = 0; j < c.height; j++)
        for (let i = 0; i < c.width; i++) {
          const [w, b] = [well, knob].map((p) => off((i + 0.5) / k, (j + 0.5) / k, p));
          const l = 0.2126 * f(d[(j * c.width + i) * 4]) + 0.7152 * f(d[(j * c.width + i) * 4 + 1]) + 0.0722 * f(d[(j * c.width + i) * 4 + 2]);
          // A line, or an edge: at each step round it, its strongest pixel.
          for (const [ring, p, near] of [[line, well, w], [rim, knob, b]] as const)
            if (Math.abs(near) < 1.3) (ring[Math.floor(((Math.atan2(j / k - p.y - p.h / 2, i / k - p.x - p.w / 2) / Math.PI + 1) / 2) * 90) % 90] ??= []).push(l);
          if (w > 2 && w < 5) of.page.push(l);
          else if (w < -1.5 && b > 0.7) (of.fill.push(l), b > 5 && of.clear.push(l)); // (clear of the knob's shadow)
          else if (b < -1.2) of.knob.push(l);
        }
      const strongest = (ring: number[][], on: number[]) => {
        const ground = on.sort((a, b) => a - b)[on.length >> 1];
        return ring.map((v) => v.reduce((a, b) => (Math.abs(b - ground) > Math.abs(a - ground) ? b : a)));
      };
      of.edge = strongest(line, of.page);
      of.rim = strongest(rim, of.clear);
      for (const v of Object.values(of)) v.sort((a, b) => a - b);
      parts.push(of);
    }
    const [on, none] = parts;
    const at = (v: number[], share: number) => v[Math.min(v.length - 1, Math.floor(v.length * share))];
    const ratio = (a: number, b: number) => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
    /** The least of `a` against `b`: each one's end that lies nearer the other. */
    const least = (a: number[], b: number[]) => +(at(a, 0.5) > at(b, 0.5) ? ratio(at(a, 0.02), at(b, 0.98)) : ratio(at(a, 0.98), at(b, 0.02))).toFixed(2);
    return {
      "knob on the colour": least(on.knob, on.fill),
      "colour on the page": least(on.clear, on.page),
      "outline on the page": least(none.edge, none.page),
      "knob on the empty track": least(none.rim, none.clear),
      "colour against the empty track": least(on.clear, none.clear),
    };
  }, shots);
  await blank.close();
  return r;
}

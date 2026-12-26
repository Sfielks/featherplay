import { expect, test, type Page } from "./test";
import { textContrast } from "./contrast";
import { demoStart, songs } from "../src/data/songs";
import { warmth } from "../src/data/desk";
import { ready, wears } from "./helpers";

// The floating panes blur only while they show. Check AA contrast on the panes and
// the opening in both themes, with warm and cool songs. The scene is in journey.spec.ts.

// Every song of the built set; the coolest and the warmest for the slow checks.
const SONGS = songs.map((s) => s.id);
const byWarmth = [...songs].sort((a, b) => warmth(a.colour) - warmth(b.colour));
const COOL_WARM = [byWarmth[0].id, byWarmth.at(-1)!.id];
const pick = async (page: Page, id: string) => {
  await page.evaluate((id) => document.querySelector<HTMLElement>(`#fly-song [data-song="${id}"]`)!.click(), id);
  await page.evaluate(() => document.querySelector<HTMLElement>("[data-window] .bar .fp-play")?.click());
  await wears(page, songs.find((s) => s.id === id)!.colour);
};
const start = async (page: Page, theme: "dark" | "light") => {
  await page.emulateMedia({ colorScheme: theme });
  await page.route("**/music/**", (r) => r.abort());
  await page.goto("/");
  await expect(page.locator("[data-first]")).toHaveAttribute("data-shown", "");
  await ready(page);
  await wears(page, songs.find((s) => s.id === demoStart.songId)!.colour);
};
const low = (rs: { text: string; ratio: number }[], label: string) => {
  expect(rs.length, label).toBeGreaterThan(0);
  return rs.filter((r) => r.ratio < 4.5).map((r) => `${label}: "${r.text}" ${r.ratio}`);
};

const SONG_PLAYER = "[data-opening] :is(.sleeve b, .sleeve small, .record-info b, .record-info small, .deck-foot .credit, .deck .clock > span)";

test("the capsule blurs the page only while it shows", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await start(page, "dark");
  const capFilter = () => page.locator("[data-site-bar] .cap-bg").evaluate((c) => getComputedStyle(c).backdropFilter);
  expect(await capFilter()).toBe("none");
  await page.evaluate(() => scrollTo(0, 3000));
  await expect(page.locator("[data-site-bar]")).toHaveAttribute("data-state", "capsule");
  expect(await capFilter()).toMatch(/blur/);
});

test("the footer has no panel: it lies on the page's own ground, at every width", async ({ page }) => {
  await page.goto("/");
  for (const width of [390, 1440]) {
    await page.setViewportSize({ width, height: 900 });
    const painted = await page.locator("footer.foot").evaluate((f) =>
      [f, f.querySelector(".frame")!].flatMap((e) => [undefined, "::before", "::after"].map((part) => getComputedStyle(e, part))).filter((c) => c.backgroundColor !== "rgba(0, 0, 0, 0)" || c.backgroundImage !== "none" || c.boxShadow !== "none" || c.backdropFilter !== "none").length);
    expect(painted, `${width}`).toBe(0);
  }
});

// The pages without the app.
const LITE = ["/method", "/credits", "/join#ABCD-2345", "/a-page-that-is-not-there"];

/** How far each pixel lies from the middle of the two four away on its row, so a slope of light counts
 *  for nothing (its strongest channel, in levels of 255; 99 % of them are nearer): of the ground alone, and
 *  of each pane over it, nothing else drawn. Four, as the browser draws a gradient with a fine pattern of
 *  its own, a level either way, that is all but the same four pixels on, and once for each gradient that
 *  lies over another: painted without a graphics card, together they set a pixel 2.5 from the ones beside
 *  it. A grain is as far off there as anywhere: one of a level and a half reads 3. */
async function grain(page: Page, panes: string[]) {
  const shots: { name: string; png: string }[] = [];
  const ground = ":is(.desk, .desk-lite)";
  for (const pane of ["", ...panes]) {
    // In the middle of the window (the page may still settle after a jump), unless it's fixed there.
    if (pane) await expect(async () => {
      await page.locator(pane).first().evaluate((e) => e.scrollIntoView({ block: "center", behavior: "instant" }));
      await page.waitForTimeout(300);
      await expect(page.locator(pane).first()).toBeInViewport({ ratio: 0.5 });
    }).toPass();
    const tag = await page.addStyleTag({
      content: `body *:not(${ground}, ${ground} *) { visibility: hidden !important; } ${pane ? `${pane}:not(#none) { visibility: visible !important; }` : ""}`,
    });
    const clip = await page.evaluate((pane) => {
      if (!pane) return { x: 0, y: 0, width: innerWidth, height: innerHeight };
      const r = document.querySelector(pane)!.getBoundingClientRect();
      // (Inside its round ends and its edges.)
      const in_ = Math.min(r.height / 2, 24);
      return { x: Math.round(r.x + in_), y: Math.round(r.y + 6), width: Math.round(r.width - 2 * in_), height: Math.round(Math.min(r.height - 12, 200, innerHeight - r.y - 6)) };
    }, pane);
    shots.push({ name: pane || "the ground", png: (await page.screenshot({ clip })).toString("base64") });
    await tag.evaluate((t) => t.remove());
  }
  const blank = await page.context().newPage();
  const found = await blank.evaluate(async (shots) => {
    const out: { name: string; step: number }[] = [];
    for (const { name, png } of shots) {
      const img = new Image();
      img.src = "data:image/png;base64," + png;
      await img.decode();
      const c = Object.assign(document.createElement("canvas"), { width: img.width, height: img.height });
      const x = c.getContext("2d")!;
      x.drawImage(img, 0, 0);
      const d = x.getImageData(0, 0, c.width, c.height).data;
      const off: number[] = [];
      const away = 4;
      for (let i = 0; i < d.length; i += 4) {
        const at = (i / 4) % c.width;
        if (at >= away && at < c.width - away) off.push(Math.max(...[0, 1, 2].map((k) => Math.abs(d[i + k] - (d[i - 4 * away + k] + d[i + 4 * away + k]) / 2))));
      }
      off.sort((a, b) => a - b);
      out.push({ name, step: off[Math.floor(off.length * 0.99)] });
    }
    return out;
  }, shots);
  await blank.close();
  return found;
}

// The owner's choice: smooth glass on a smooth ground. (The grain that lay there set them 3 to 13 off.)
for (const theme of ["dark", "light"] as const) {
  test(`neither the ground nor the glass has a grain, on a desktop, a phone or the other pages (${theme})`, async ({ page }) => {
    const found: string[] = [];
    const note = (at: string, all: { name: string; step: number }[]) => found.push(...all.filter((g) => g.step > 2).map((g) => `${at}, ${g.name}: ${g.step}`));
    await page.setViewportSize({ width: 1440, height: 900 });
    await start(page, theme);
    note("desktop", await grain(page, ["[data-site-bar] [data-ground]"]));
    await page.evaluate(() => document.querySelector("#light")!.scrollIntoView());
    await expect(page.locator("[data-site-bar]")).toHaveAttribute("data-state", "capsule");
    await page.waitForTimeout(1000);
    note("desktop, further down", await grain(page, ["[data-site-bar] .cap-bg"]));
    await page.evaluate(() => scrollTo(0, document.documentElement.scrollHeight));
    await page.waitForTimeout(1000);
    note("footer", await grain(page, ["footer .frame"]));
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto("/#app");
    await expect(page.locator(".dock-bar")).toBeVisible();
    await page.waitForTimeout(1500);
    note("phone", await grain(page, ["[data-shape-switch] .track", ".dock-bar"]));
    for (const path of LITE) {
      await page.goto(path);
      await page.waitForTimeout(300);
      note(path, await grain(page, ["[data-site-bar] [data-ground]"]));
    }
    expect(found).toEqual([]);
  });
}

/** The footer's words under AA, at the page's end. */
async function footer(page: Page, label: string) {
  await page.evaluate(() => scrollTo({ top: document.documentElement.scrollHeight, behavior: "instant" }));
  await expect(page.locator("footer .foot-legal")).toBeInViewport({ ratio: 1 });
  await page.waitForTimeout(600);
  return low(await textContrast(page, "footer :is(a, p, h2, .foot-legal > span)", 40), label);
}

for (const theme of ["dark", "light"] as const) {
  for (const size of [{ width: 1440, height: 900 }, { width: 2560, height: 1270 }]) {
    // Two tests, each staying where its words are: the way to the app and back for every song took
    // most of the time.
    test(`the bar's words and the opening's on the glass are AA over it, every song (${theme}, ${size.width})`, async ({ page }) => {
      test.setTimeout(90_000);
      await page.setViewportSize(size);
      await start(page, theme);
      const found: string[] = [];
      for (const id of SONGS) {
        await pick(page, id);
        found.push(...low(await textContrast(page, "[data-site-bar] .bn, [data-site-bar] .b-sec .lbl"), `${id} bar`));
        found.push(...low(await textContrast(page, "[data-opening] h1, [data-opening] .promise"), `${id} opening`));
      }
      expect(found).toEqual([]);
    });

    test(`the words beside the app on the glass are AA over it, every song (${theme}, ${size.width})`, async ({ page }) => {
      test.setTimeout(90_000);
      await page.setViewportSize(size);
      await start(page, theme);
      await page.evaluate(() => document.getElementById("app")!.scrollIntoView({ behavior: "instant" }));
      await page.waitForTimeout(500);
      const found: string[] = [];
      for (const id of SONGS) {
        await pick(page, id);
        found.push(...low(await textContrast(page, "[data-head] .line, [data-col] .t-lede, [data-col] .meta, [data-col] .credit a, [data-col] .credit"), `${id} words`));
      }
      expect(found).toEqual([]);
    });
  }

  test(`the player at the journey's end has its words AA over the plain ground, every song (${theme})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width: 1440, height: 900 });
    await start(page, theme);
    await page.evaluate(() => document.getElementById("journey-song")!.scrollIntoView({ behavior: "instant" }));
    const found: string[] = [];
    for (const id of SONGS) {
      await pick(page, id);
      found.push(...low(await textContrast(page, SONG_PLAYER, 16), id));
    }
    expect(found).toEqual([]);
  });

  test(`the capsule and the song's flyout keep their words AA (${theme})`, async ({ page }) => {
    test.setTimeout(90_000);
    /** The capsule with its parts at their places. */
    const atRest = async () => {
      await expect(page.locator("[data-site-bar]")).toHaveAttribute("data-state", "capsule");
      await expect.poll(() => page.locator("[data-site-bar]").evaluate((bar) => bar.getAnimations({ subtree: true }).filter((a) => a.playState === "running").length)).toBe(0);
    };
    await page.setViewportSize({ width: 1440, height: 900 });
    await start(page, theme);
    const found: string[] = [];
    for (const id of COOL_WARM) {
      await pick(page, id);
      // The song's flyout over the app window.
      await page.evaluate(() => document.getElementById("app")!.scrollIntoView({ behavior: "instant" }));
      // From the page's foot the story first runs back to its start, and opens this flyout itself in its tray on
      // the way: a press then closes it.
      await expect(page.locator("[data-stage] .first > .head")).toHaveCSS("opacity", "1");
      await expect(page.locator("#fly-song")).toBeHidden();
      // (On its way there the song's button moves out from under the pointer between a press and its release.)
      await atRest();
      await page.locator("[data-site-bar] [data-np]").click();
      await expect(page.locator("#fly-song")).toBeVisible();
      await page.waitForTimeout(400);
      found.push(...low(await textContrast(page, "#fly-song .fq-title, #fly-song .fq-artist, #fly-song .fq-time"), `${id} flyout`));
      await page.evaluate(() => document.getElementById("fly-song")!.hidePopover());
      // The capsule over two sections.
      for (const sec of ["light", "questions"]) {
        // With a frame that comes late, as on a busy machine: the bar hears of the section after it.
        await page.evaluate((s) => {
          document.getElementById(s)!.scrollIntoView();
          setTimeout(() => {
            for (const from = performance.now(); performance.now() - from < 500; );
          });
        }, sec);
        // The capsule at rest over this section: while its parts glide to their places, another
        // part's icon passes through the box a name was measured in.
        await expect(page.locator(`[data-site-bar] .b-nav [data-sec="${sec}"]`)).toHaveAttribute("aria-current", "true");
        await atRest();
        found.push(...low(await textContrast(page, "[data-site-bar] .b-sec[aria-current] .lbl"), `${id} capsule over ${sec}`));
      }
    }
    expect(found).toEqual([]);
  });

  test(`the footer's words are AA on the page's ground, every song (${theme})`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width: 1440, height: 900 });
    await start(page, theme);
    const found: string[] = [];
    for (const id of SONGS) {
      await pick(page, id);
      found.push(...(await footer(page, `${id} footer`)));
    }
    expect(found).toEqual([]);
  });

  for (const width of [1440, 390])
    test(`the footer's words are AA on the other pages too (${theme}, ${width})`, async ({ page }) => {
      test.setTimeout(90_000);
      await page.setViewportSize({ width, height: 900 });
      await page.emulateMedia({ colorScheme: theme });
      const found: string[] = [];
      for (const path of LITE) {
        await page.goto(path);
        found.push(...(await footer(page, `${path} footer`)));
      }
      expect(found).toEqual([]);
    });
}

for (const theme of ["dark", "light"] as const) {
  test(`/method, /credits, /join and the 404 lie on the same desk, drawn cheaply, their words AA over it (${theme})`, async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.emulateMedia({ colorScheme: theme });
    const found: string[] = [];
    for (const path of LITE) {
      const images: string[] = [];
      page.on("request", (r) => r.resourceType() === "image" && images.push(r.url()));
      await page.goto(path);
      await expect(page.locator(".desk-lite")).toHaveCount(1);
      await page.waitForTimeout(500);
      // No picture for the sheet: gradients only.
      expect(images.filter((u) => /\/img\//.test(u)), path).toEqual([]);
      found.push(...low(await textContrast(page, "main h1, main h2, main p, main li:not(:has(img))", 14), path));
    }
    expect(found).toEqual([]);
  });
}

// The desk's lit corner stays where it is while the page scrolls over it: every text that
// passes through the top left on the way down is AA there too (large text 3), at each place.
/** Each text passing through the top left of the window, at places `step` px apart from `from`
 *  to the page's end, under AA there (large text 3). */
async function cornerPass(page: Page, label: string, from: number, step = 360) {
  const found: string[] = [];
  const end = await page.evaluate(() => document.documentElement.scrollHeight - innerHeight);
  for (let y = Math.max(0, from); y <= end; y += step) {
    await page.evaluate((y) => scrollTo(0, y), y);
    await page.waitForTimeout(450);
    const n = await page.evaluate(() => {
      let n = 0;
      for (const el of document.querySelectorAll<HTMLElement>("main :is(h1, h2, h3, p, li, a, td, th, dt, dd, figcaption, summary), footer :is(h2, p, a)")) {
        if (el.closest("[data-stage]")) continue;
        // Kept for assistive technology only (clipped away where the story shows them).
        let up: Element | null = el;
        let clipped = false;
        while (up && !clipped) {
          clipped = getComputedStyle(up).clipPath === "inset(50%)";
          up = up.parentElement;
        }
        if (clipped) continue;
          if (el.querySelector("p, li, h2, h3, a, td") || el.closest("[data-replica], [data-piece], .win-body, .explorer")) continue;
          // Its own words (not only a row of drawn buttons, each on its own ground).
          if (![...el.childNodes].some((c) => c.nodeType === 3 && c.textContent!.trim())) continue;
          const r = el.getBoundingClientRect();
          if (!r.width || r.top < 0 || r.left > innerWidth * 0.5 || r.top > innerHeight * 0.45) continue;
          // Shown, and not clipped away or covered (a closed answer, a pane over it), nor part
          // under the floating bar as it passes: its top, middle and foot are all its own.
          if (!el.checkVisibility({ opacityProperty: true, visibilityProperty: true, contentVisibilityAuto: true })) continue;
          // Across its width too: the capsule sits at the top centre, so a line can start clear
          // of it at the left and run under it.
          const own = (y: number) =>
            [r.left + Math.min(r.width, 40) / 2, r.left + r.width / 2, r.right - Math.min(r.width, 40) / 2].every((x) => {
              const hit = document.elementFromPoint(x, y);
              return !!hit && (el.contains(hit) || hit.contains(el));
            });
          if (![r.top + 2, r.top + r.height / 2, r.bottom - 2].every(own)) continue;
          const cs = getComputedStyle(el);
          const px = parseFloat(cs.fontSize);
          const large = px >= 24 || (px >= 18.66 && Number(cs.fontWeight) >= 700);
          el.dataset.corner = large ? "l" : "s";
          n++;
        }
        return n;
      });
    if (n) {
      for (const [k, min] of [["s", 4.5], ["l", 3]] as const)
        found.push(...(await textContrast(page, `[data-corner="${k}"]`, 40)).filter((r) => r.ratio < min).map((r) => `${label} y=${y}: "${r.text}" ${r.ratio}`));
      await page.evaluate(() => document.querySelectorAll("[data-corner]").forEach((e) => e.removeAttribute("data-corner")));
    }
  }
  return found;
}

test("dark: text scrolling through the desk's lit corner stays AA at every place", async ({ page }) => {
  test.setTimeout(240_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  await start(page, "dark");
  const found: string[] = [];
  for (const id of COOL_WARM) {
    await pick(page, id);
    const stageEnd = await page.locator("[data-stage]").evaluate((s) => s.getBoundingClientRect().bottom + scrollY);
    found.push(...(await cornerPass(page, id, stageEnd - 900)));
  }
  expect(found).toEqual([]);
});

test("dark: on /method and /credits too, text scrolling through the lit corner stays AA", async ({ page }) => {
  test.setTimeout(240_000);
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.emulateMedia({ colorScheme: "dark" });
  const found: string[] = [];
  for (const path of ["/method", "/credits"]) {
    await page.goto(path);
    await page.waitForTimeout(500);
    found.push(...(await cornerPass(page, path, 0, 300)));
  }
  expect(found).toEqual([]);
});

// The skip links show at the top left, over the brightest of the desk: their focus ring lies on
// a halo of the page's own ground, so it reads at 3 or more over any desk, in both themes.
for (const theme of ["dark", "light"] as const) {
  test(`the skip links' focus ring lies on its own ground (${theme})`, async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await start(page, theme);
    for (const sel of ["a.skip[href='#main']", "[data-opening] .skip", "a.skip-app"]) {
      const link = page.locator(sel);
      await page.keyboard.press("Tab");
      await link.focus();
      await expect(link).toBeFocused();
      const ring = await link.evaluate((el) => {
        const cs = getComputedStyle(el);
        const m = /(rgba?\([^)]*\)|color\([^)]*\))\s+0px\s+0px\s+0px\s+([\d.]+)px/.exec(cs.boxShadow);
        return { outline: cs.outlineColor, width: parseFloat(cs.outlineWidth), offset: parseFloat(cs.outlineOffset), halo: m?.[1] ?? "", spread: Number(m?.[2] ?? 0) };
      });
      expect(ring.halo, `${sel} has a halo`).not.toBe("");
      expect(ring.spread, `${sel} halo under the whole ring`).toBeGreaterThanOrEqual(ring.offset + ring.width);
      const lum = (c: string) => {
        const unit = c.startsWith("color(") ? 1 : 255;
        const [r, g, b] = c.replace(/^color\(srgb/, "").match(/[\d.]+/g)!.slice(0, 3).map((v) => {
          const s = Number(v) / unit;
          return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
        });
        return 0.2126 * r + 0.7152 * g + 0.0722 * b;
      };
      const [x, y] = [lum(ring.outline), lum(ring.halo)].sort((p, q) => q - p);
      expect((x + 0.05) / (y + 0.05), sel).toBeGreaterThanOrEqual(3);
    }
  });
}

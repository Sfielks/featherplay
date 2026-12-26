import { expect, test, type Page } from "@playwright/test";
import { laidOut } from "./helpers";

// What the page costs while a song plays, with a section on screen (not only at the top): the
// review found 5.3 % of the main thread at 1x and 68 restyles a second with "Kept" in view (the
// scrobble ring's transition restarted every second, the window's progress thumb animated
// unseen, the replicas' animations running off screen) and every element restyled for the
// song colour's fade. The causes are checked directly; one measured ceiling guards the rest.
test.use({ viewport: { width: 1440, height: 900 } });

async function playAt(page: Page, id: string) {
  await page.route("**/music/**", (r) => r.abort());
  await page.goto("/");
  await page.evaluate(() => document.querySelector<HTMLElement>("#fly-song [data-do='play']")!.click());
  await expect(page.locator("html")).toHaveAttribute("data-playing", "true");
  // Once the sections have their heights: one laid out later would push this one out of view,
  // where the page rightly does less (no fades, no clocks).
  await laidOut(page);
  // And once the opening's scene is there: it fades in when it has its first picture, wherever the
  // page is by then.
  await expect(page.locator(".journey canvas")).toHaveCSS("opacity", "1", { timeout: 15_000 });
  await page.evaluate((id) => document.getElementById(id)!.scrollIntoView(), id);
  await page.waitForTimeout(1200);
  // The backdrop's own fade as the page leaves the top starts from nothing: past it. (A glide on a
  // busy machine gets there later than the wait above.)
  await expect.poll(() => page.evaluate(() => document.querySelector("[data-desk]")!.hasAttribute("data-low") && !document.getAnimations().some((a) => ((a.effect as KeyframeEffect).target as Element).matches(".k-calm")))).toBe(true);
}

/** What runs: every running animation, by what it animates and where. */
const running = (page: Page) =>
  page.evaluate(() =>
    document
      .getAnimations()
      .filter((a) => a.playState === "running")
      .map((a) => {
        const t = (a.effect as KeyframeEffect).target as Element;
        const r = t.getBoundingClientRect();
        return {
          what: (a as CSSAnimation).animationName || (a as CSSTransition).transitionProperty || "script",
          cls: String((t as HTMLElement).className?.toString() ?? ""),
          inView: r.bottom > 0 && r.top < innerHeight && r.width > 0,
          section: t.closest("section")?.id ?? "",
          shown: getComputedStyle(t).opacity !== "0",
        };
      }),
  );

test("while a song plays with Kept on screen, nothing animates unseen and the scrobble line runs on the compositor", async ({ page }) => {
  await playAt(page, "kept");
  // Sampled over some 5 s of the song, not one snapshot: a lyric line or two changes in that
  // time, and Make it yours' window, its foot under the bar, keeps its lines still (its lyrics
  // are off screen).
  const off = new Set<string>();
  const unseen = new Set<string>();
  for (let i = 0; i < 50; i++) {
    for (const a of await running(page)) {
      // Off screen, only in the section being read (the rest wait out of view, or aren’t rendered).
      if (!a.inView && a.section !== "kept") off.add(`${a.section}: ${a.what} on ${a.cls.split(" ")[0]}`);
      if (!a.shown) unseen.add(`${a.section}: ${a.what} on ${a.cls.split(" ")[0]}`);
    }
    await page.waitForTimeout(100);
  }
  expect([...off], "off screen").toEqual([]);
  expect([...unseen], "unseen").toEqual([]);
  // The scrobble line: one linear transform animation to the song's end, not a style a step.
  const line = page.locator("[data-sc-fill]").first();
  // (Scrolled to by the page: a line that moves is never "stable" enough for the locator's own.)
  await line.evaluate((el) => el.scrollIntoView({ block: "center" }));
  await expect.poll(() => line.evaluate((el) => el.getAnimations().map((a) => Object.keys((a.effect as KeyframeEffect).getKeyframes()[0]).includes("transform")))).toEqual([true]);
});

test("at the top, playing: the window's progress runs, its unseen thumb doesn't", async ({ page }) => {
  await page.route("**/music/**", (r) => r.abort());
  await page.goto("/#app");
  await page.locator("[data-window] .bar .fp-play").click();
  await expect(page.locator("html")).toHaveAttribute("data-playing", "true");
  // (A line starts on the frame after the change, src/demo/lines.ts.)
  await expect.poll(async () => (await running(page)).some((a) => a.cls.includes("fill"))).toBe(true);
  const now = await running(page);
  expect(now.filter((a) => a.cls.includes("thumb"))).toEqual([]);
  // Advancing the clock must not replace the compositor animation on each tick.
  const continuous = await page.locator("[data-window] [data-progress]").evaluate(async (el) => {
    const before = el.getAnimations()[0];
    await new Promise((resolve) => setTimeout(resolve, 1250));
    return !!before && el.getAnimations()[0] === before;
  });
  expect(continuous).toBe(true);
  // Pointed at, the thumb shows and runs with the song.
  await page.locator("[data-window] [data-seek-line]").hover();
  await expect.poll(async () => (await running(page)).some((a) => a.cls.includes("thumb") && a.what === "script")).toBe(true);
});

test("a song change fades the colour where it is worn, not on every element of the page", async ({ page }) => {
  await playAt(page, "lyrics");
  const after = await page.evaluate(
    () =>
      new Promise<{ body: number; card: number }>((r) => {
        document.querySelector<HTMLElement>("#fly-song [data-do='play']:not([aria-current])")!.click();
        requestAnimationFrame(() =>
          requestAnimationFrame(() =>
            r({
              body: document.body.getAnimations().length,
              // (Its field's three bands fade, fields.css --w-*.)
              card: Math.min(1, document.querySelector(".lyric-card")!.getAnimations().filter((a) => (a as CSSTransition).transitionProperty.startsWith("--w-")).length),
            }),
          ),
        );
      }),
  );
  expect(after).toEqual({ body: 0, card: 1 });
});

test("measured: with each section on screen while a song plays, the page restyles at most a few times a second", async ({ page }) => {
  test.setTimeout(90_000);
  await playAt(page, "light");
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Performance.enable");
  const m = async () => Object.fromEntries((await cdp.send("Performance.getMetrics")).metrics.map((x) => [x.name, x.value]));
  const found: string[] = [];
  const ids = await page.evaluate(() => [...document.querySelectorAll("main > section[id]")].map((s) => s.id).filter((id) => id !== "app"));
  // Every section seen once first: what plays once as it comes into view has played.
  for (const id of ids) {
    await page.evaluate((id) => document.getElementById(id)!.scrollIntoView(), id);
    await page.waitForTimeout(400);
  }
  await page.waitForTimeout(1500);
  for (const id of ids) {
    await page.evaluate((id) => document.getElementById(id)!.scrollIntoView(), id);
    // The song to its last lyric line, so no line change, song change or scrobble falls in the
    // 3 s measured (each is its own moment of work, a fade in every lyrics view shown, not the
    // steady cost): the opening song has a long instrumental outro.
    await page.evaluate(() => [...document.querySelectorAll<HTMLElement>("[data-window] .line")].at(-1)!.click());
    // Arrived (the bar marks the section, the sections around it render), then 3 s.
    await page.waitForTimeout(2000);
    const a = await m();
    await page.waitForTimeout(3000);
    const b = await m();
    const styles = (b.RecalcStyleCount - a.RecalcStyleCount) / 3;
    if (styles > 30) found.push(`${id}: ${styles} restyles a second`);
  }
  expect(found).toEqual([]);
});

test("offscreen players stop animating during playback and the opening catches up on return", async ({ page }) => {
  await playAt(page, "download");
  const scrub = page.locator("[data-opening] .deck input");
  const before = await scrub.inputValue();
  const off: string[] = [];
  // Some 6 s of the song: several line changes.
  for (let i = 0; i < 60; i++) {
    for (const a of await running(page)) if (!a.inView && a.section !== "download") off.push(`${a.section}: ${a.what} on ${a.cls.split(" ")[0]}`);
    await page.waitForTimeout(100);
  }
  expect([...new Set(off)]).toEqual([]);
  expect(await scrub.inputValue()).toBe(before);
  await page.evaluate(() => scrollTo(0, 0));
  await expect.poll(async () => Number(await scrub.inputValue())).toBeGreaterThan(Number(before));
});

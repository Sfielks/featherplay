import { expect, type Page } from "@playwright/test";
import { songs } from "../src/data/songs";

/** The opening's scene never comes, so its stills stay. Its script is answered with one that never
 *  finishes: a request left open keeps WebKit's page from ever being loaded, when something else is
 *  still on its way as the scene is asked for. */
export const withoutScene = (page: Page) =>
  page.route(/\/_astro\/scene\.[^/]+\.js$/, (r) => r.fulfill({ contentType: "text/javascript", body: "await new Promise(() => {});" }));

/** Replay a five-notch flick in 150 ms. Separate mouse.wheel round trips
 *  can take longer than a steady turn on a software renderer. */
export async function flick(page: Page, way: number, x: number, y: number) {
  const taken = await page.evaluate(async ({ way, x, y }) => {
    const start = performance.now();
    const events = [];
    for (const ms of [0, 38, 75, 113, 150]) {
      while (performance.now() < start + ms) await new Promise(requestAnimationFrame);
      const event = new WheelEvent("wheel", { deltaY: way * 100, view: window, bubbles: true, cancelable: true });
      Object.defineProperty(event, "timeStamp", { value: start + ms });
      events.push(!document.elementFromPoint(x, y)!.dispatchEvent(event));
    }
    return events;
  }, { way, x, y });
  expect(taken).toEqual([true, true, true, true, true]);
}

/** Waits until the first screen's window is sized and placed (src/demo/window.ts). */
export async function wake(page: Page) {
  await expect(page.locator("[data-window]")).toHaveClass(/\bplaced\b/);
  // An in-flight window transition changes where the title bar can be grabbed.
  await expect.poll(() => page.locator("[data-window]").evaluate((w) => w.getAnimations().length), { timeout: 3000 }).toBe(0);
  // Nor may the page still be on its way to `#app`, or what is above it finding its height: the
  // window at one place on the screen for some frames.
  await expect
    .poll(() =>
      page.locator("[data-window]").evaluate(
        (w) =>
          new Promise<boolean>((done) => {
            const at = () => Object.values(w.getBoundingClientRect().toJSON()).join();
            const from = at();
            const t0 = performance.now();
            let frames = 0;
            const look = () => {
              if (at() !== from) return done(false);
              if (++frames > 6 && performance.now() - t0 > 150) return done(true);
              requestAnimationFrame(look);
            };
            requestAnimationFrame(look);
          }),
      ),
    )
    .toBe(true);
}

/** Scrolls something below the pinned story into view: its section first (a section that
 *  waits to render, content-visibility, gives its insides no true place until it has), then,
 *  once the sections on the way have rendered and settled, the thing itself. */
export async function reach(page: Page, selector: string) {
  const el = page.locator(selector).first();
  await el.evaluate((e) => e.closest("main > section")?.scrollIntoView());
  await page.waitForTimeout(150);
  await el.scrollIntoViewIfNeeded();
  await page.waitForTimeout(250);
  await el.scrollIntoViewIfNeeded();
  await page.waitForTimeout(100);
}

/** Waits until no section is left waiting to be laid out (just after a fresh load they are
 *  released one at a time, src/scripts/release.ts: up to 400 ms each on a busy machine). */
export async function laidOut(page: Page, timeout = 20_000) {
  await expect
    .poll(() => page.evaluate(() => [...document.querySelectorAll("main > section, body > footer")].filter((s) => getComputedStyle(s).contentVisibility === "auto").length), { timeout })
    .toBe(0);
}

/** Waits until the page is all there: its first paint and sections, its fonts, and every picture asked
 *  for by now (one below the screen may still wait to be). Not `networkidle`: that is half a second
 *  without a request, which says nothing about the page and on a busy machine may not come. */
export async function ready(page: Page) {
  await expect(page.locator("html")).not.toHaveClass(/\bbooting\b/);
  await laidOut(page);
  await expect
    .poll(
      () =>
        page.evaluate(() => {
          const near = (i: HTMLImageElement) => {
            const b = i.getBoundingClientRect();
            return b.bottom > 0 && b.top < innerHeight && b.right > 0 && b.left < innerWidth;
          };
          const pictures = [...document.images].filter((i) => !i.complete && i.checkVisibility() && (i.loading !== "lazy" || near(i))).map((i) => i.currentSrc || i.src);
          return document.fonts.status === "loaded" ? pictures : ["fonts", ...pictures];
        }),
      { timeout: 20_000 },
    )
    .toEqual([]);
}

/** Gives the page `ownFont(shift)`: whether a layout shift is only the headline taking its own font
 *  after the first paint, as it does on a busy machine. The two fonts' heights are rounded to whole
 *  pixels, which moves it by one, once. Any other move still counts. Before the page loads. */
export async function headlineFont(page: Page) {
  await page.addInitScript(() => {
    type Shift = PerformanceEntry & { sources?: { node?: Node | null; previousRect: DOMRect; currentRect: DOMRect }[] };
    let taken = false;
    (window as unknown as { ownFont: (e: Shift) => boolean }).ownFont = ({ sources = [] }) => {
      const only = !taken && sources.length > 0 && sources.every(({ node, previousRect: a, currentRect: b }) => {
        const el = node instanceof Element ? node : node?.parentElement;
        return el?.closest("h1") && Math.abs(b.x - a.x) <= 1 && Math.abs(b.y - a.y) <= 1;
      });
      if (only) taken = true;
      return only;
    };
  });
}

/** Waits until no colour (or anything else a style eases) is still on its way in the element: on a busy
 *  machine a fade takes longer than its own time. */
export async function faded(page: Page, selector: string) {
  await expect
    .poll(() => page.locator(selector).first().evaluate((el) => el.getAnimations({ subtree: true }).filter((a) => a instanceof CSSTransition && a.playState !== "finished").length), { timeout: 10_000 })
    .toBe(0);
}

/** Waits until nothing in the element is easing or gliding any more (what repeats for ever aside), for
 *  two looks in a row: a song's words can set off after its colours. */
export async function rests(page: Page, selector: string) {
  let calm = 0;
  await expect
    .poll(async () => {
      const moving = await page.locator(selector).first().evaluate((el) =>
        el.getAnimations({ subtree: true }).filter((a) => a.playState === "running" && Number(a.effect!.getComputedTiming().endTime) < 3000).length);
      calm = moving ? 0 : calm + 1;
      return calm;
    }, { timeout: 10_000 })
    .toBeGreaterThan(1);
}

/** Waits until the page wears this song's colour: the ground behind it (src/demo/desk.ts) shows it, no
 *  fade to it or on from it is under way, and nothing else on the page is easing to its place (a line that
 *  runs to the song's end aside). Measured sooner, the ground is still the last song's. */
export async function wears(page: Page, colour: string) {
  await expect
    .poll(
      () =>
        page.evaluate(() => {
          const slots = [...document.querySelectorAll<HTMLElement>("[data-desk] [data-slot]")];
          const easing = document.getAnimations().filter((a) => !(a instanceof CSSAnimation) && a.playState === "running" && Number(a.effect!.getComputedTiming().endTime) < 3000);
          return slots.some((s) => s.classList.contains("fading")) || easing.length ? "on its way" : slots.find((s) => s.classList.contains("front"))!.dataset.key?.split(":")[1];
        }),
      { timeout: 10_000 },
    )
    .toBe(colour);
}

/** A spot in the window's title bar row that drags it: 96 of the app's px in from its left
 *  (clear of Back on Now playing, on the name on the browse pages), 24 down (the row's middle),
 *  as a small box. */
export async function grip(page: Page) {
  return page.locator("[data-window] [data-replica]").evaluate((e: HTMLElement) => {
    const b = e.getBoundingClientRect();
    const k = b.width / e.offsetWidth;
    // (Free space: past the Lyrics pill of the song's page, before the browse pages' buttons.)
    return { x: b.left + 180 * k, y: b.top + 18 * k, width: 10 * k, height: 12 * k };
  });
}

/** The window's visible box on screen, in CSS px. */
export async function windowBox(page: Page) {
  return (await page.locator("[data-window]").boundingBox())!;
}

/** Serve the home page with one song's lyrics left out, before the player reads the set. */
export async function withoutLyrics(page: Page, id: string) {
  const list = songs.map((song) => song.id === id ? { ...song, lyrics: [] } : song);
  const json = JSON.stringify(list).replaceAll("&", "&amp;").replaceAll("<", "&lt;");
  await page.route((url) => url.pathname === "/", async (route) => {
    const res = await route.fetch();
    const body = await res.text();
    const block = /<template data-songs>[\s\S]*?<\/template>/;
    if (!block.test(body)) throw new Error("Missing song set on the home page");
    await route.fulfill({ response: res, body: body.replace(block, () => `<template data-songs>${json}</template>`) });
  });
}

/** Collects CSP violations, console errors and uncaught errors from now on. `missing` is a
 *  path expected to answer 404, whose own "Failed to load resource" isn't a problem. */
export async function watch(page: Page, missing?: string) {
  const seen: string[] = [];
  page.on("console", (m) => {
    if (m.type() !== "error") return;
    const at = m.location().url;
    if (missing && at && new URL(at).pathname === missing && m.text().includes("status of 404")) return;
    seen.push(`console: ${m.text()} (${at})`);
  });
  page.on("pageerror", (e) => seen.push(`error: ${e.message}`));
  await page.addInitScript(() => {
    const w = window as unknown as { __csp: string[] };
    w.__csp = [];
    document.addEventListener("securitypolicyviolation", (e) =>
      w.__csp.push(`csp: ${e.effectiveDirective} blocked ${e.blockedURI || "inline"} (${e.sourceFile}:${e.lineNumber})`),
    );
  });
  return async () => [...seen, ...(await page.evaluate(() => (window as unknown as { __csp: string[] }).__csp))];
}

/** No frame is told it came more than 60 ms after the last, however long it took: the scene is never
 *  judged too slow to draw, which would turn the page plain half-way (that has a test of its own).
 *  For what must hold on the stage whatever the speed of the machine. Before the page loads. */
export const steady = (page: Page) =>
  page.addInitScript(() => {
    const raf = window.requestAnimationFrame.bind(window);
    let real = 0;
    let told = 0;
    window.requestAnimationFrame = (f) =>
      raf((now) => {
        if (now !== real) told = real ? told + Math.min(60, now - real) : now;
        real = now;
        f(told);
      });
  });

/** The page's clock goes on 16 ms with each frame, however long this machine takes for one, and a picture
 *  of the 3D scene is finished as soon as it's asked for: for what the page does on a slow machine, which
 *  the test then plays itself with `pass` (ms). Its own slowness, without a graphics card, would come on top. */
export const ownClock = (page: Page) =>
  page.addInitScript(() => {
    const frame = requestAnimationFrame.bind(window);
    let clock = performance.now();
    performance.now = () => clock;
    window.requestAnimationFrame = (fn) => frame(() => fn(clock));
    const beat = () => {
      clock += 16;
      frame(beat);
    };
    frame(beat);
    WebGL2RenderingContext.prototype.clientWaitSync = function () { return this.ALREADY_SIGNALED; };
    (window as unknown as { pass: (ms: number) => void }).pass = (ms) => { clock += ms; };
  });

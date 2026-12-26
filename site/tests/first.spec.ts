import { expect, test, type Page } from "./test";
import { grip, laidOut, wake } from "./helpers";
import { release, sizeLabel } from "../src/data/release";
import { songs } from "../src/data/songs";
import { warmth } from "../src/data/desk";

// The first screen (Stage.astro, src/scripts/first.ts): the study's composition, the shelf of
// sleeves, its two notes, the arrival, and the desk's frosted glass behind it (Desk.astro).
// The songs are the built set's: the first, the last, and one between with a colour of its own.
const [first, mid, last] = [songs[0], songs[3], songs[5]];
const firstPlay = "Play a song";

const box = (page: Page, sel: string) => page.locator(sel).first().evaluate((e) => e.getBoundingClientRect().toJSON() as DOMRect);
const shown = (page: Page) => expect(page.locator("[data-first]")).toHaveAttribute("data-shown", "");
const apart = (a: DOMRect, b: DOMRect) => a.right <= b.left + 0.5 || b.right <= a.left + 0.5 || a.bottom <= b.top + 0.5 || b.bottom <= a.top + 0.5;

test.describe("at 2560 x 1270", () => {
  test.use({ viewport: { width: 2560, height: 1270 } });
  test("the window opens from the middle of the headline's second line, on the frame's right edge, whole; the shelf under the words, level with its foot", async ({ page }) => {
    await page.goto("/#app");
    await shown(page);
    await wake(page);
    await page.waitForTimeout(1400);
    const [l2, win, shelf, col, bar, head, width] = await Promise.all([
      box(page, "[data-head] .line:nth-child(2)"),
      box(page, "[data-window]"),
      box(page, "[data-shelf]"),
      box(page, "[data-col]"),
      box(page, "[data-site-bar] [data-row]"),
      box(page, "[data-head]"),
      page.evaluate(() => document.documentElement.clientWidth),
    ]);
    expect(Math.abs(win.top - (l2.top + l2.height / 2))).toBeLessThan(8);
    expect(win.right).toBeLessThanOrEqual(2560);
    expect(win.bottom).toBeLessThanOrEqual(1270);
    expect(win.width).toBeGreaterThan(1150);
    // The capsule leaves the headline and the window clear.
    expect(bar.bottom).toBeLessThan(head.top);
    expect(bar.bottom).toBeLessThan(win.top);
    expect(Math.abs(win.right + head.left - width)).toBeLessThan(4);
    // The shelf: three by two, each cover once, under the words, its foot level with the window's.
    expect(shelf.top).toBeGreaterThan(col.bottom);
    expect(Math.abs(shelf.bottom - win.bottom)).toBeLessThan(6);
    expect(Math.abs(shelf.left - head.left)).toBeLessThan(2);
    const tops = await page.locator("[data-shelf] .sleeve").evaluateAll((s) => new Set(s.map((e) => Math.round(e.getBoundingClientRect().top / 40))).size);
    expect(tops).toBe(2);
    const covers = await page.locator("[data-shelf] .sleeve img").evaluateAll((s) => s.map((e) => (e as HTMLImageElement).getAttribute("src")));
    expect(covers.length).toBe(6);
    expect(new Set(covers).size).toBe(covers.length);
    // "not a screenshot" over the window, in free ground; "drop one on the player" over the shelf.
    for (const id of ["screenshot", "sleeves"]) {
      const n = page.locator(`[data-note='${id}']`);
      await expect(n).toHaveAttribute("data-on", "");
      const words = await n.locator(":scope > span").evaluate((e) => e.getBoundingClientRect().toJSON() as DOMRect);
      for (const b of [bar, win, shelf, col, l2]) expect(apart(words, b), id).toBe(true);
    }
  });
});

test("in a tall room (half a 2560 screen) the words and the shelf sit side by side, the window beneath", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 1270 });
  await page.goto("/#app");
  await shown(page);
  await expect(page.locator("[data-first]")).toHaveAttribute("data-laid", "tall");
  const [col, shelf, win] = await Promise.all([box(page, "[data-col]"), box(page, "[data-shelf]"), box(page, "[data-window]")]);
  expect(shelf.left).toBeGreaterThan(col.right);
  expect(win.top).toBeGreaterThanOrEqual(shelf.bottom);
  expect(win.bottom).toBeLessThanOrEqual(1270);
});

test("at 1280 x 720, where the wide app's lyrics would fall under 13 px, the window is the app's narrow layout", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto("/#app");
  await shown(page);
  await wake(page);
  const app = await page.locator("[data-window]").evaluate((w) => ({ w: w.offsetWidth, s: w.getBoundingClientRect().width / w.offsetWidth }));
  expect(app.w).toBeLessThanOrEqual(720);
  // Its lyrics (20 or 22 app px) at 13 px or more on the page.
  expect((app.w < 600 ? 20 : 22) * app.s).toBeGreaterThanOrEqual(13);
  const [col, shelf, win] = await Promise.all([box(page, "[data-col]"), box(page, "[data-shelf]"), box(page, "[data-window]")]);
  expect(apart(col, shelf)).toBe(true);
  expect(apart(shelf, win)).toBe(true);
});

test("on a phone: one column, the words, then the window; no shelf (the bar's song button picks)", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/#app");
  await shown(page);
  await expect(page.locator("[data-first]")).toHaveAttribute("data-laid", "stack");
  const [l1, col, win] = await Promise.all([box(page, "[data-head] .line"), box(page, "[data-col]"), box(page, "[data-window]")]);
  // The headline's first line fits the width.
  expect(l1.right).toBeLessThanOrEqual(390);
  expect(win.top).toBeGreaterThan(col.bottom);
  await expect(page.locator("[data-shelf]")).toBeHidden();
});

test(`${firstPlay} plays the first song, then says Pause; pressed again it pauses`, async ({ page }) => {
  await page.goto("/");
  await shown(page);
  const play = page.getByRole("button", { name: firstPlay, exact: true });
  await play.click();
  await expect(page.locator("html")).toHaveAttribute("data-playing", "true");
  const pause = page.locator("[data-play-toggle]");
  await expect(pause).toHaveText("Pause");
  await pause.click();
  await expect(page.locator("html")).toHaveAttribute("data-playing", "false");
  await expect(pause).toHaveText("Play");
});

test.describe("the sleeves", () => {
  test.use({ viewport: { width: 1920, height: 1080 } });
  test.beforeEach(async ({ page }) => {
    await page.goto("/#app");
    await shown(page);
    await wake(page);
    await page.waitForTimeout(1300);
  });
  const title = (page: Page) => page.locator("[data-window] [data-bar-title]");

  test("Enter on one plays it, and it is marked as the one playing; its title shows on focus", async ({ page }) => {
    const s = page.locator(`[data-sleeve='${first.id}']`);
    await s.focus();
    await expect(s.locator(".sl-tip")).toHaveCSS("opacity", "1");
    await page.keyboard.press("Enter");
    await expect(title(page)).toHaveText(first.title);
    await expect(page.locator("html")).toHaveAttribute("data-playing", "true");
    await expect(s).toHaveAttribute("data-current", "");
    // Said, not only shown.
    await expect(s).toHaveAttribute("aria-current", "true");
    await expect(page.locator("[data-sleeve][data-current]")).toHaveCount(1);
  });

  test("a click plays it", async ({ page }) => {
    await page.locator(`[data-sleeve='${last.id}']`).click();
    await expect(title(page)).toHaveText(last.title);
    await expect(page.locator("html")).toHaveAttribute("data-playing", "true");
  });

  test("dropped on the player it plays; the window rings while it is over it; dropped elsewhere it goes back", async ({ page }) => {
    const s = page.locator(`[data-sleeve='${first.id}']`);
    const from = (await s.boundingBox())!;
    const win = (await page.locator("[data-window]").boundingBox())!;
    // Dropped on the empty desk first: nothing.
    await page.mouse.move(from.x + 20, from.y + 20);
    await page.mouse.down();
    await page.mouse.move(from.x + 60, from.y - 40, { steps: 5 });
    await page.mouse.up();
    await page.waitForTimeout(400);
    await expect(page.locator("html")).not.toHaveAttribute("data-playing", "true");
    // Then onto the window.
    await page.mouse.move(from.x + 20, from.y + 20);
    await page.mouse.down();
    await page.mouse.move(win.x + win.width / 2, win.y + win.height / 2, { steps: 8 });
    await expect(page.locator("[data-window]")).toHaveAttribute("data-drop", "");
    await page.mouse.up();
    await expect(page.locator("[data-window]")).not.toHaveAttribute("data-drop", "");
    await expect(title(page)).toHaveText(first.title);
    await expect(page.locator(".carry")).toHaveCount(0);
  });

  test("carrying a sleeve reads no style on each move (the window's box is taken once, at pick-up)", async ({ page }) => {
    const s = page.locator(`[data-sleeve='${first.id}']`);
    const from = (await s.boundingBox())!;
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Performance.enable");
    await page.mouse.move(from.x + 20, from.y + 20);
    await page.mouse.down();
    await page.mouse.move(from.x + 30, from.y + 10, { steps: 2 });
    const count = async () => (await cdp.send("Performance.getMetrics")).metrics.find((m) => m.name === "RecalcStyleCount")!.value;
    const before = await count();
    // Moves with no frame between them: only a forced read restyles inside each.
    await page.evaluate(
      ([x, y, id]) => {
        const el = document.querySelector(`[data-sleeve='${id}']`)!;
        for (let i = 0; i < 40; i++) el.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, clientX: x + i * 8, clientY: y - i * 4, pointerId: 1, pointerType: "mouse" }));
      },
      [from.x + 30, from.y + 10, first.id] as const,
    );
    const forced = (await count()) - before;
    await page.mouse.up();
    expect(forced).toBeLessThan(5);
  });

  test("Escape puts a carried sleeve back, even over the window", async ({ page }) => {
    const s = page.locator(`[data-sleeve='${first.id}']`);
    const from = (await s.boundingBox())!;
    const win = (await page.locator("[data-window]").boundingBox())!;
    await page.mouse.move(from.x + 20, from.y + 20);
    await page.mouse.down();
    await page.mouse.move(win.x + win.width / 2, win.y + win.height / 2, { steps: 8 });
    await expect(page.locator("[data-window]")).toHaveAttribute("data-drop", "");
    await page.keyboard.press("Escape");
    await expect(page.locator("[data-window]")).not.toHaveAttribute("data-drop", "");
    await page.mouse.up();
    await page.waitForTimeout(400);
    await expect(page.locator("html")).not.toHaveAttribute("data-playing", "true");
    await expect(page.locator(".carry")).toHaveCount(0);
  });
});

// A tablet: phones have no shelf.
test.describe("the sleeves on a touch screen", () => {
  test.use({ viewport: { width: 820, height: 1180 }, hasTouch: true, isMobile: true });
  test("a swipe that starts on a sleeve scrolls the page, as one beside the shelf does", async ({ page }) => {
    await page.goto("/");
    await shown(page);
    const s = page.locator("[data-sleeve]").first();
    await s.scrollIntoViewIfNeeded();
    await page.waitForTimeout(300);
    const cdp = await page.context().newCDPSession(page);
    const swipe = async (x: number, y: number) => {
      const before = await page.evaluate(() => scrollY);
      // A finger 250 px up the screen, unhurried: its moves further apart than the scroll
      // story's wait before it settles the page (src/scripts/story.ts), as a slow device's
      // are; the page stays with the finger all the same, not taken back by a glide.
      await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y }] });
      for (let i = 1; i <= 10; i++) {
        await cdp.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x, y: y - i * 25 }] });
        await page.waitForTimeout(120);
      }
      await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
      await page.waitForTimeout(300);
      return (await page.evaluate(() => scrollY)) - before;
    };
    const b = (await s.boundingBox())!;
    const [x, y] = [b.x + b.width / 2, b.y + b.height / 2];
    expect(await page.evaluate(([x, y]) => !!document.elementFromPoint(x, y)?.closest("[data-sleeve]"), [x, y])).toBe(true);
    // (A finger moves 250 px; the page follows by most of it, less where it nears its end.)
    expect(await swipe(x, y)).toBeGreaterThan(100);
    // And beside the shelf, the same.
    expect(await swipe(8, y)).toBeGreaterThan(100);
  });
});

test("the notes step aside while the window is away from home (dragged)", async ({ page }) => {
  await page.setViewportSize({ width: 2560, height: 1270 });
  await page.goto("/#app");
  await shown(page);
  await wake(page);
  await page.waitForTimeout(1400);
  const note = page.locator("[data-note='screenshot']");
  await expect(note).toHaveCSS("opacity", "1");
  const t = await grip(page);
  await page.mouse.move(t.x + 5, t.y + 5);
  await page.mouse.down();
  await page.mouse.move(t.x - 200, t.y + 40, { steps: 6 });
  await page.mouse.up();
  await expect(note).toHaveCSS("opacity", "0");
});

test("the opening is simply there, with the demo still below it", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.goto("/");
  await shown(page);
  const running = await page.evaluate(() => ({
    window: document.querySelector("[data-window]")!.getAnimations().length,
    songs: document.querySelector("[data-opening] .copy")!.getAnimations({ subtree: true }).length,
  }));
  expect(running).toEqual({ window: 0, songs: 0 });
  await expect.poll(() => page.evaluate(() => document.querySelector("[data-opening]")!.getAnimations({ subtree: true }).filter((a) => a.playState === "running").length)).toBe(0);
});

test.describe("reduced motion", () => {
  test.use({ reducedMotion: "reduce", viewport: { width: 1920, height: 1080 } });
  test("the first screen is simply there: no arrival (the app's own short fades inside the window aside)", async ({ page }) => {
    await page.goto("/#app");
    await shown(page);
    const n = await page.evaluate(() => document.querySelector("[data-stage]")!.getAnimations({ subtree: true }).filter((a) => !(a instanceof CSSTransition) && !(a.effect as KeyframeEffect).target!.closest("[data-replica]")).map((a) => `${(a as CSSAnimation).animationName ?? "script"} ${(a.effect as KeyframeEffect).target!.className}`));
    expect(n).toEqual([]);
    await expect(page.locator("[data-note='screenshot']")).toHaveAttribute("data-on", "");
    // The sleeves keep their place under the words (the story, off here, once cleared it).
    await page.waitForTimeout(600);
    const [shelf, col] = await Promise.all([box(page, "[data-shelf]"), box(page, "[data-col]")]);
    expect(shelf.top).toBeGreaterThan(col.bottom);
    expect(Math.abs(shelf.left - col.left)).toBeLessThan(2);
  });
});

test.describe("the desk", () => {
  test.use({ viewport: { width: 1440, height: 900 } });
  test("a song's colour comes in by fading the second slot over the first, 900 ms, nothing animating inside the masked layers", async ({ page }) => {
    await page.goto("/");
    await shown(page);
    const front = () => page.locator("[data-desk] [data-slot].front").getAttribute("data-key");
    expect(await front()).toBe(`dark:${first.colour}`);
    await page.evaluate((id) => document.querySelector<HTMLElement>(`#fly-song [data-song="${id}"]`)!.click(), last.id);
    // The new tones are painted out of sight first, then the fade starts.
    await expect(page.locator("[data-desk] [data-slot].fading.in")).toHaveCount(1);
    const fade = await page.evaluate(() => {
      const f = document.querySelector("[data-desk] [data-slot].fading")!;
      const anims = document.querySelector("[data-desk]")!.getAnimations({ subtree: true }).filter((a) => a instanceof CSSTransition);
      return { duration: getComputedStyle(f).transitionDuration, props: [...new Set(anims.map((a) => (a as CSSTransition).transitionProperty))] };
    });
    expect(fade.duration).toBe("0.9s");
    expect(fade.props).toEqual(["opacity"]);
    await expect.poll(front, { timeout: 2000 }).toBe(`dark:${last.colour}`);
  });
  test("the desk stays calm under the reading sections and when the footer comes into view", async ({ page }) => {
    await page.goto("/");
    await shown(page);
    const desk = page.locator("[data-desk]");
    const calm = page.locator("[data-desk] [data-slot].front .k-calm");
    await expect(desk).not.toHaveAttribute("data-low", /.*/);
    await expect(calm).toHaveCSS("visibility", "hidden");
    // The sections laid out first: one still taking its height would move Make it yours (which
    // has the light back) into the middle of the window after the scroll.
    await laidOut(page);
    await page.evaluate(() => document.getElementById("kept")!.scrollIntoView());
    await expect(desk).toHaveAttribute("data-low", "");
    await expect.poll(() => calm.evaluate((c) => Number(getComputedStyle(c).opacity))).toBeGreaterThan(0.8);
    await page.evaluate(() => scrollTo(0, document.documentElement.scrollHeight));
    await expect(page.locator("footer")).toBeInViewport();
    await expect(desk).toHaveAttribute("data-low", "");
  });
  test("at rest the slot underneath is hidden (nothing blended on every frame without a GPU)", async ({ page }) => {
    await page.goto("/");
    await shown(page);
    await expect(page.locator("[data-desk] [data-slot]:not(.front)")).toHaveCSS("visibility", "hidden");
    await expect(page.locator("[data-desk] [data-slot].front")).toHaveCSS("visibility", "visible");
  });
  test("a second song within the fade waits for it: the fading slot is never cut short", async ({ page }) => {
    await page.goto("/");
    await shown(page);
    const pick = (id: string) => page.evaluate((id) => document.querySelector<HTMLElement>(`#fly-song [data-song="${id}"]`)!.click(), id);
    await pick(last.id);
    await expect(page.locator("[data-desk] [data-slot].fading.in")).toHaveCount(1);
    await page.waitForTimeout(400);
    // Frame by frame across the second change: the slot that takes the new song's tones comes in
    // from out of sight, a little a frame (once it was repainted while still showing). A little:
    // no more than the 900 ms fade can move in the time since the last frame (its curve, ease,
    // is 2.3 times its average speed at its steepest), with room; a slow frame on a busy machine
    // is a larger step, not a cut.
    const cut = await page.evaluate(async ([id, colour]) => {
      const slots = [...document.querySelectorAll<HTMLElement>("[data-desk] [data-slot]")];
      const bad: string[] = [];
      let last = -1;
      let lastT = 0;
      document.querySelector<HTMLElement>(`#fly-song [data-song="${id}"]`)!.click();
      for (let i = 0; i < 120; i++) {
        const t = await new Promise<number>((r) => requestAnimationFrame(r));
        const s = slots.find((x) => x.dataset.key?.endsWith(colour));
        if (!s) continue;
        const o = Number(getComputedStyle(s).opacity);
        const step = Math.max(0.15, (1.2 * 2.3 * (t - lastT)) / 900);
        if (last < 0 ? o > 0.05 : o - last > step) bad.push(`frame ${i}: ${last.toFixed(3)} to ${o.toFixed(3)}${last < 0 ? "" : ` in ${Math.round(t - lastT)} ms`}`);
        last = o;
        lastT = t;
      }
      return bad;
    }, [mid.id, mid.colour] as const);
    expect(cut).toEqual([]);
    // And it ends on the second song's tones.
    await expect.poll(() => page.locator("[data-desk] [data-slot].front").getAttribute("data-key"), { timeout: 4000 }).toBe(`dark:${mid.colour}`);
  });
  test("a warm song's dark desk falls nearer to black away from its lit corner than the study's did", async ({ page }) => {
    await page.goto("/");
    await shown(page);
    // The set's warmest cover.
    const warm = [...songs].sort((a, b) => warmth(b.colour) - warmth(a.colour))[0];
    await page.evaluate((id) => document.querySelector<HTMLElement>(`#fly-song [data-song="${id}"]`)!.click(), warm.id);
    await expect.poll(() => page.locator("[data-desk] [data-slot].front").getAttribute("data-key"), { timeout: 4000 }).toBe(`dark:${warm.colour}`);
    const ground = await page.locator("[data-desk] [data-slot].front .k-ground").evaluate((g) => getComputedStyle(g).backgroundColor);
    // oklch(L C h): the study's ground was L 0.15; warmth takes it down to 0.09.
    const L = Number(/oklch\(([\d.]+)/.exec(ground)![1]);
    expect(L).toBeLessThan(0.11);
  });
  test("the theme switch fades between the themes' own tones", async ({ page }) => {
    await page.goto("/");
    await shown(page);
    // Watched from before the press: the fade is over in 160 ms, and a busy machine cuts it shorter (theme.ts).
    await page.evaluate(() => {
      const w = window as unknown as { faded: string[] };
      w.faded = [];
      new MutationObserver((ms) => {
        for (const { target } of ms) if ((target as HTMLElement).matches(".fading.theme")) w.faded.push((target as HTMLElement).dataset.tones!);
      }).observe(document.querySelector("[data-desk]")!, { attributes: true, attributeFilter: ["class"], subtree: true });
    });
    await expect(page.locator("[data-desk] [data-slot].front")).toHaveAttribute("data-tones", "dark");
    await page.locator("[data-site-bar] [data-theme-toggle]").click();
    // It ends with the light tones in front, and nothing left of the fade, however it went.
    await expect(page.locator("[data-desk] [data-slot].front")).toHaveAttribute("data-tones", "light", { timeout: 2000 });
    await expect(page.locator("[data-desk] [data-slot].fading")).toHaveCount(0);
    expect(new Set(await page.evaluate(() => (window as unknown as { faded: string[] }).faded))).toEqual(new Set(["light"]));
  });
});

test.describe("on a phone", () => {
  test.use({ isMobile: true, hasTouch: true });
  test("a toolbar showing or hiding (the height alone changing) never resizes the window", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 664 });
    await page.goto("/");
    const win = page.locator("[data-window]");
    const size = () => win.evaluate((el) => `${Math.round(el.getBoundingClientRect().width)}x${Math.round(el.getBoundingClientRect().height)}`);
    // At rest: its opening (from 0.9 of its size) done.
    await expect.poll(() => win.evaluate((el) => el.getAnimations().length)).toBe(0);
    // And measured for this screen: until then it has the size it's written with, 1440 x 852.
    await expect.poll(async () => parseInt(await size())).toBeLessThan(390);
    const before = await size();
    // (As a phone's browser does it: the page's height changes, the least it can be doesn't.)
    const cdp = await page.context().newCDPSession(page);
    const least = () => page.evaluate(() => {
      const probe = document.createElement("i");
      probe.style.cssText = "position: fixed; height: 100svh";
      document.body.append(probe);
      const height = probe.offsetHeight;
      probe.remove();
      return [innerHeight, height];
    });
    await cdp.send("Emulation.setSmallViewportHeightDifferenceOverride", { difference: 86 });
    await page.setViewportSize({ width: 390, height: 750 });
    await expect.poll(least).toEqual([750, 664]);
    await page.waitForTimeout(400);
    expect(await size()).toBe(before);
  });
});

test.describe("reduced motion on a desktop", () => {
  test.use({ viewport: { width: 1568, height: 880 }, reducedMotion: "reduce" });
  test("the window's switch sits right under it, at its right edge, on the first screen", async ({ page }) => {
    await page.goto("/#app");
    const sw = page.locator("[data-shape-switch]");
    await expect(page.locator("[data-steps]")).toHaveAttribute("data-lifted", "");
    const s = (await page.locator("[data-win-slot]").boundingBox())!;
    const b = (await sw.boundingBox())!;
    expect(Math.abs(b.x + b.width - (s.x + s.width))).toBeLessThan(1.5);
    expect(b.y - (s.y + s.height)).toBeGreaterThan(0);
    expect(b.y - (s.y + s.height)).toBeLessThan(40);
    expect(b.y + b.height).toBeLessThan(880);
    // Lifting the switch after first paint must not shift a deep link further down.
    const delta = await page.locator("[data-steps]").evaluate((steps) => {
      const before = steps.clientHeight;
      steps.removeAttribute("data-lifted");
      const change = steps.clientHeight - before;
      steps.setAttribute("data-lifted", "");
      return change;
    });
    expect(delta).toBe(0);
  });
});

test.describe("on a phone, the app under the dock", () => {
  test.use({ viewport: { width: 390, height: 844 } });
  test("the switch has the player, its queue, its lyrics and the tray, and each is what the window shows", async ({ page }) => {
    await page.goto("/");
    const win = page.locator("[data-window]");
    const steps = page.locator("[data-steps]");
    const pick = (name: string) => steps.getByRole("radio", { name, exact: true });
    // A phone's window is the narrow app already: there is no Whole to pick (its text would be a
    // few px tall), and nothing of a desktop's words.
    await expect(steps.getByRole("radio")).toHaveCount(4);
    await expect(pick("Player")).toBeChecked();
    await expect(steps.getByRole("heading")).toHaveCount(0);
    // The window is to look at: nothing in it takes a press or the focus, and it has no player bar.
    await expect(page.locator("[inert]").filter({ has: win })).toHaveCount(1);
    await expect(win.locator(".bar")).toBeHidden();
    const shows = { Player: ".stage", "Up next": ".queue", Lyrics: "[data-lines]" } as const;
    for (const name of ["Up next", "Lyrics", "Player"] as const) {
      await pick(name).check();
      await expect(win).not.toHaveAttribute("data-minimised", /.*/);
      for (const [other, part] of Object.entries(shows)) {
        const there = win.locator(part).filter({ visible: true });
        if (other === name) await expect(there.first(), `${name}: its own`).toBeVisible();
        else if (other !== "Player") await expect(there, `${name}: ${other} away`).toHaveCount(0);
      }
    }
    await pick("Tray").check();
    await expect(win).toHaveAttribute("data-minimised", "");
    await expect(win).toBeHidden();
    await pick("Player").check();
    await expect(win).not.toHaveAttribute("data-minimised", /.*/);
    await expect(win).toBeVisible();
  });
});

// Download picks the visitor's system (boot.js, Stage.astro): the file and its size there,
// the section elsewhere.
test.describe("Download, by the visitor's system", () => {
  const ua = {
    windows: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36",
    linux: "Mozilla/5.0 (X11; Linux x86_64; rv:145.0) Gecko/20100101 Firefox/145.0",
    arm: "Mozilla/5.0 (X11; Linux aarch64; rv:145.0) Gecko/20100101 Firefox/145.0",
    mac: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
    android: "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Mobile Safari/537.36",
  };
  const linux = release.linux!;
  const win = release.installer!;
  const cases = [
    { name: "Windows", ua: ua.windows, href: win.url, label: "Download featherplay for Windows", line: `${sizeLabel(win)}, version ${release.version} · Also for Linux` },
    { name: "Linux", ua: ua.linux, href: linux.appImage.url, label: "Download featherplay for Linux", line: `${sizeLabel(linux.appImage)}, version ${release.version} · Also for Windows` },
    { name: "Linux on Arm", ua: ua.arm, href: linux.appImageArm!.url, label: "Download featherplay for Linux", line: `${sizeLabel(linux.appImageArm!)}, version ${release.version} · Also for Windows` },
    { name: "a Mac", ua: ua.mac, href: "#download", label: "Download", line: `Version ${release.version}, for Windows and Linux` },
    { name: "a phone", ua: ua.android, href: "#download", label: "Download", line: `Version ${release.version}, for Windows and Linux` },
  ];
  for (const c of cases)
    test(`on ${c.name}`, async ({ browser }) => {
      const context = await browser.newContext({ userAgent: c.ua, viewport: { width: 1440, height: 900 } });
      const page = await context.newPage();
      await page.goto("/");
      await shown(page);
      const stage = page.locator("[data-stage] [data-col]");
      await expect(page.locator("[data-opening]").getByRole("link", { name: c.label, exact: true })).toHaveAttribute("href", c.href);
      await expect(page.locator("[data-opening] .deck [data-pick]")).toHaveAttribute("href", c.href);
      await expect(stage.locator(".meta")).toHaveText(c.line, { useInnerText: true });
      if (c.line.includes("Also")) await expect(stage.locator(".meta").getByRole("link")).toHaveAttribute("href", "#download");
      await context.close();
    });
});

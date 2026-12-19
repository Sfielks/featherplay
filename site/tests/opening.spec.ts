import { expect, test, type Page } from "@playwright/test";
import { songs, demoStart } from "../src/data/songs";

test("the sleeve opens onto the current lyric and keeps a manual choice through track changes", async ({ page }) => {
  await page.goto("/");
  const room = page.locator("[data-opening]");
  const picks = room.locator(".pick");
  const cover = room.locator(".cover-switch");
  await expect(picks).toHaveCount(songs.length);
  await expect(room.locator(".jacket[data-place='0']")).toHaveAttribute("data-song", demoStart.songId);
  await room.locator("[data-play-toggle]").click();
  await expect(room.locator(".record-line[aria-current]")).toHaveText("She dreams in blue");
  await room.locator(".flip").click();
  await expect(room).not.toHaveAttribute("data-words", "");
  await expect(room.locator(".flip")).toHaveText("Show lyrics");
  await picks.nth(1).click();
  await expect(room).not.toHaveAttribute("data-words", "");
  await expect(page.locator("[data-window] [data-bar-title]")).toHaveText(songs[1].title);
  await expect(room.locator("[data-credit-all]")).toHaveAttribute("href", "/credits#" + songs[1].id);
  await cover.click();
  await expect(room).toHaveAttribute("data-words", "");
  await picks.last().click();
  await expect(cover).toBeDisabled();
  await expect(room).not.toHaveAttribute("data-words", "");
  await picks.first().click();
  await expect(room).toHaveAttribute("data-words", "");
  await room.locator(".transport .pp").click();
  await expect(room).not.toHaveAttribute("data-turning", "");
  await expect(room).toHaveAttribute("data-words", "");
});

test("number keys never outline the whole opening after a background click", async ({ page }) => {
  await page.setViewportSize({ width: 2000, height: 1100 });
  await page.goto("/");
  const opening = page.locator("[data-opening]");
  await expect(page.locator("[data-keys]")).toBeVisible();
  await page.mouse.click(23, 600);
  await expect(opening).toBeFocused();
  await page.keyboard.press("4");
  await expect(opening.locator(".pick").nth(3)).toHaveAttribute("aria-current", "true");
  await page.evaluate(() => scrollTo(0, 969));
  const style = await opening.evaluate(el => getComputedStyle(el).outlineStyle);
  expect(style).toBe("none");
});

test("the keyboard song label clears the waveform on small screens", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/");
  await expect(page.locator("[data-keys]")).toBeVisible();
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowLeft");
  const name = page.locator(".pick-name").last();
  await expect(name).toBeVisible();
  for (const width of [390, 320, 760]) {
    await page.setViewportSize({ width, height: 844 });
    const label = (await name.boundingBox())!;
    const deck = (await page.locator(".deck").boundingBox())!;
    expect(label.y + label.height).toBeLessThan(deck.y);
    expect(label.x).toBeGreaterThanOrEqual(0);
    expect(label.x + label.width).toBeLessThanOrEqual(width);
  }
});

test("Tab visits the current lyric once and arrows browse without seeking", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/");
  const opening = page.locator("[data-opening]");
  await expect(page.locator("[data-keys]")).toBeVisible();
  await opening.locator(".cover-switch").click();
  const current = opening.locator(".record-line[aria-current]");
  const next = current.locator("xpath=../following-sibling::li[1]/button");
  const nextTime = await next.getAttribute("data-at");
  const lastPick = opening.locator(".pick").last();
  await lastPick.focus();
  await page.keyboard.press("Tab");
  await expect(current).toBeFocused();
  await expect(current).toBeInViewport();
  expect(await page.evaluate(() => scrollY)).toBe(0);
  await page.keyboard.press("ArrowDown");
  await expect(next).toBeFocused();
  await expect(page.locator("html")).not.toHaveAttribute("data-playing", "true");
  await page.keyboard.press("Tab");
  await expect(opening.locator(".flip")).toBeFocused();
  await page.keyboard.press("Shift+Tab");
  await expect(current).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(current).toHaveAttribute("data-at", nextTime!);
  await expect(page.locator("html")).toHaveAttribute("data-playing", "true");
  expect(await page.evaluate(() => scrollY)).toBe(0);
});

test("seek by waveform, keyboard and lyric line with reduced motion", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  const room = page.locator("[data-opening]");
  const seek = room.getByRole("slider");
  await seek.press("Home");
  await seek.press("ArrowRight");
  await expect(seek).toHaveAttribute("aria-valuetext", "0:01");
  const box = (await seek.boundingBox())!;
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  expect(Math.abs(Number(await seek.inputValue()) - songs[0].durationMs / 2)).toBeLessThan(1500);
  await room.locator(".cover-switch").click();
  const next = room.locator(".record-line[aria-current]").locator("xpath=../following-sibling::li[1]/button");
  const at = Number(await next.getAttribute("data-at"));
  await next.click();
  await expect(room.locator(".record-line[aria-current]")).toHaveAttribute("data-at", String(at));
  await expect(page.locator("html")).toHaveAttribute("data-playing", "true");
  await expect(room.locator(".label")).toHaveCSS("animation-name", "none");
});

test("the record player fits small phones, tablet, short laptop and wide desktop", async ({ page }) => {
  await page.goto("/");
  for (const [width, height] of [[320, 568], [390, 844], [430, 932], [760, 1024], [768, 1024], [1024, 600], [1280, 720], [1440, 900], [2560, 1270]]) {
    await page.setViewportSize({ width, height });
    const room = page.locator("[data-opening]");
    const boxes = await room.evaluate((el) => {
      const rect = (s: string) => el.querySelector(s)!.getBoundingClientRect();
      return {
        outside: [...el.querySelectorAll(".pick, .jacket[data-place='0'], .calls a, .deck, .scrub")].some((e) => {
          const b = e.getBoundingClientRect();
          return b.left < 0 || b.right > document.documentElement.clientWidth;
        }),
        lines: Math.round(rect("h1").height / parseFloat(getComputedStyle(el.querySelector("h1")!).lineHeight)),
        clear: rect(".jacket[data-place='0']").bottom < rect(".deck").top,
      };
    });
    expect(boxes, String(width)).toEqual({ outside: false, lines: width < 761 ? 2 : 3, clear: true });
  }
});

test("the enlarged record clears the edge between the deck and the desktop demo", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  const opening = page.locator("[data-opening]");
  await opening.locator(".cover-switch").click();
  await expect(opening).toHaveAttribute("data-words", "");
  for (const [width, height] of [[390, 844], [1024, 600], [1280, 720], [1440, 900], [2560, 1440]]) {
    await page.setViewportSize({ width, height });
    const room = await opening.evaluate((el) =>
      el.getBoundingClientRect().bottom - el.querySelector(".vinyl")!.getBoundingClientRect().bottom,
    );
    expect(room, String(width)).toBeGreaterThan(16);
  }
});

// The extra controls disappear before the compact player finishes shrinking.
const deckWidth = (page: Page) => page.locator("[data-opening] .deck").evaluate(el => {
  const surface = parseFloat(getComputedStyle(el, "::before").width);
  return surface * el.getBoundingClientRect().width / el.offsetWidth;
});

// Click where the visitor sees Play. Scrolling the transformed button into
// view can itself reverse the fold, even when the button is fully on screen.
async function playCompact(page: Page) {
  const play = page.locator("[data-opening] .deck .pp");
  await expect.poll(() => deckWidth(page)).toBeCloseTo(394, 0);
  await expect.poll(() => play.evaluate(async el => {
    const y = el.getBoundingClientRect().y;
    await new Promise(requestAnimationFrame);
    await new Promise(requestAnimationFrame);
    return y === el.getBoundingClientRect().y;
  })).toBe(true);
  const box = (await play.boundingBox())!;
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await expect(page.locator("html")).toHaveAttribute("data-playing", "true");
}

test("the deck hands play to the desktop and comes back on reverse scroll", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/");
  const opening = page.locator("[data-opening]");
  const deck = opening.locator(".deck");
  const player = page.locator("[data-window] .bar");
  const move = (progress: number) => page.evaluate((p) => {
    scrollTo(0, Math.round((scrollY + document.getElementById("app")!.getBoundingClientRect().top) * p));
  }, progress);
  await expect(page.locator("[data-first]")).toHaveAttribute("data-shown", "");
  await move(.45);
  await expect(opening).toHaveAttribute("data-carry", "compact");
  await expect(page.locator("[data-win-body]")).toHaveCSS("opacity", "0");
  await playCompact(page);
  // Compare the last visible frame with the first app controls. The fold
  // runs through the handoff without waiting for another scroll event.
  const before = await deck.evaluate(async el => {
    const play = el.querySelector(".pp")!;
    const peer = document.querySelector("[data-window] .bar .play")!;
    const top = scrollY + document.getElementById("app")!.getBoundingClientRect().top;
    scrollTo(0, Math.round(top * .77));
    let box = play.getBoundingClientRect();
    while (getComputedStyle(el).visibility !== "hidden") {
      if (getComputedStyle(peer).visibility !== "hidden") throw new Error("Two visible play buttons");
      box = play.getBoundingClientRect();
      await new Promise(requestAnimationFrame);
    }
    return box.toJSON();
  });
  await expect(deck).toBeHidden();
  const after = (await player.locator(".play").boundingBox())!;
  for (const key of ["x", "y", "width", "height"] as const) {
    expect(Math.abs(after[key] - before[key]), key).toBeLessThan(2);
  }
  await move(.84);
  await expect(opening).toHaveAttribute("data-carry", "joined");
  await expect(deck).toBeHidden();
  await player.locator(".play").click();
  await expect(page.locator("html")).not.toHaveAttribute("data-playing", "true");
  await move(.45);
  await expect(deck.locator(".pp")).toBeVisible();
  await move(0);
  await expect(opening).not.toHaveAttribute("data-carry");
  await expect(deck).toHaveCSS("transform", "none");
  await expect(player).toHaveCSS("translate", "none");
  await page.emulateMedia({ reducedMotion: "reduce" });
  await move(.45);
  await expect(deck).toHaveCSS("transform", "none");
  await expect(page.locator("[data-win-body]")).toHaveCSS("clip-path", "none");
});

test("the compact Play button keeps its position and focus after a record shortcut", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/");
  const opening = page.locator("[data-opening]");
  const play = opening.locator(".deck .pp");
  await expect(page.locator("[data-first]")).toHaveAttribute("data-shown", "");
  await page.evaluate(() => scrollTo(0, 410));
  await expect(opening).toHaveAttribute("data-carry", "compact");
  await playCompact(page);
  expect(await page.evaluate(() => scrollY)).toBe(410);
  await play.focus();
  const before = (await play.boundingBox())!;
  await page.keyboard.press("2");
  await page.evaluate(() => scrollBy(0, 4));
  await page.evaluate(() => new Promise(requestAnimationFrame));
  expect(Math.abs((await play.boundingBox())!.x - before.x)).toBeLessThan(2);
  await page.evaluate(() => scrollTo(0, 751));
  const appPlay = page.locator("[data-window] .bar .play");
  await expect(appPlay).toBeFocused();
  await page.evaluate(() => scrollTo(0, 410));
  await expect(play).toBeFocused();
  expect(await page.evaluate(() => scrollY)).toBe(410);

  // A fast scroll in either direction can skip the joined frame completely.
  await page.evaluate(() => document.getElementById("app")!.scrollIntoView({ behavior: "instant" }));
  await expect(opening).not.toHaveAttribute("data-carry", /.+/);
  await expect(appPlay).toBeFocused();
  await page.evaluate(() => scrollTo(0, 410));
  await expect(opening).toHaveAttribute("data-carry", "compact");
  await expect(play).toBeFocused();
  expect(await page.evaluate(() => scrollY)).toBe(410);
});

test("one wheel notch keeps the compact player steady until the window opens", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/");
  await expect(page.locator("[data-first]")).toHaveAttribute("data-shown", "");
  await page.evaluate(() => scrollTo(0, 410));
  await expect.poll(() => deckWidth(page)).toBeCloseTo(394, 0);
  // Both ends used to look right. In between, the player would spread
  // out and drop, then spring back when the pause timer fired.
  await page.mouse.move(20, 250);
  const deck = page.locator("[data-opening] .deck");
  const left = (await deck.boundingBox())!.x;
  await page.mouse.wheel(0, 120);
  const movement = await deck.evaluate(async (el, left) => {
    const until = performance.now() + 700;
    let sideways = 0, lowest = 0;
    do {
      await new Promise(requestAnimationFrame);
      const rect = el.getBoundingClientRect();
      sideways = Math.max(sideways, Math.abs(rect.left - left));
      lowest = Math.max(lowest, rect.top);
    } while (performance.now() < until);
    return { sideways, bounce: lowest - el.getBoundingClientRect().top };
  }, left);
  await expect.poll(() => page.evaluate(() => scrollY)).toBe(530);
  expect(movement.sideways).toBeLessThan(1);
  expect(movement.bounce).toBeLessThan(1);
  expect(await deckWidth(page)).toBeCloseTo(394, 0);
});

test("pausing the fold leaves a usable player without moving the page", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/");
  const opening = page.locator("[data-opening]");
  const deck = opening.locator(".deck");
  const body = page.locator("[data-win-body]");
  await expect(page.locator("[data-first]")).toHaveAttribute("data-shown", "");
  const move = (y: number) => page.evaluate(y => scrollTo(0, y), y);
  await move(135);
  // Allow the scroll and initial layout to paint before starting the fold.
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await expect(opening).not.toHaveAttribute("data-carry");
  expect(await page.evaluate(() => scrollY)).toBe(135);

  const edge = await deck.evaluate(async el => {
    scrollTo(0, 265);
    let overhang = -Infinity;
    while (!el.closest('[data-carry="compact"]')) {
      if (el.closest('[data-carry="fold"]')) {
        const rect = el.getBoundingClientRect();
        const width = parseFloat(getComputedStyle(el, "::before").width) * rect.width / el.offsetWidth;
        overhang = Math.max(overhang, el.querySelector(".extras")!.getBoundingClientRect().right - rect.left - width);
      }
      await new Promise(requestAnimationFrame);
    }
    return overhang;
  });
  expect(edge).toBeGreaterThan(-Infinity);
  expect(edge).toBeLessThanOrEqual(1);
  const width = () => deckWidth(page);
  await expect.poll(width).toBeCloseTo(394, 0);
  expect(await page.evaluate(() => scrollY)).toBe(265);
  await move(271);
  await page.evaluate(() => new Promise(requestAnimationFrame));
  expect(await width()).toBeCloseTo(394, 0);

  // Back up just past the midpoint. A slight reversal shouldn't send
  // the player all the way across the screen again after the pause.
  await move(201);
  await page.waitForTimeout(300); // allow the idle timer to fire
  await expect.poll(width).toBeCloseTo(394, 0);

  await move(621);
  await expect(opening).toHaveAttribute("data-carry", "joined");
  await expect(body).toHaveCSS("opacity", "1");
  expect(await page.evaluate(() => scrollY)).toBe(621);
  await move(540);
  await expect.poll(width).toBeCloseTo(394, 0);
  await expect(body).toHaveCSS("opacity", "0");
  expect(await page.evaluate(() => scrollY)).toBe(540);
});

test("dragging a record to the deck plays the chosen song", async ({ page }) => {
  await page.goto("/");
  const room = page.locator("[data-opening]");
  await room.locator(".pick").last().dragTo(room.locator(".record-info"));
  await expect(room.locator("[data-bind=title]")).toHaveText(songs.at(-1)!.title);
  await expect(page.locator("html")).toHaveAttribute("data-playing", "true");
});

for (const width of [390, 760]) {
  test(`the cover reaches the header and returns on a reverse scroll at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 1024 });
    await page.goto("/");
    const bar = page.locator("[data-site-bar]");
    const thumb = bar.locator(".np-thumb");
    const cover = page.locator(".deck .cover-switch");
    const skip = page.locator(".skip-app");
    await expect(skip).toHaveCSS("opacity", "0");
    await expect(page.locator("[data-first]")).toHaveAttribute("data-shown", "");
    const start = (await cover.boundingBox())!;
    const move = (y: number) => page.evaluate(y => scrollTo(0, y), start.y - y);
    await move(180);
    await expect(bar).toHaveAttribute("data-receive", "");
    await expect(thumb).toHaveCSS("opacity", "0");
    await move(55);
    await page.setViewportSize({ width, height: 1025 });
    await move(55);
    await expect.poll(async () => {
      const a = (await cover.boundingBox())!;
      const b = (await thumb.boundingBox())!;
      return Math.max(Math.abs(a.x - b.x), Math.abs(a.width - b.width));
    }).toBeLessThan(3);
    await move(10);
    await expect(thumb).toHaveCSS("opacity", "1");
    await expect(thumb).toBeInViewport();
    await expect(cover).toBeHidden();
    await move(start.y);
    await expect(cover).toBeVisible();
    await expect(bar).toHaveAttribute("data-front", "");
    await expect(bar).not.toHaveAttribute("data-receive");
  });
}

test.describe("phone gestures", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });
  test("a flick changes the song and a vertical swipe scrolls past the record", async ({ page, browserName }) => {
    test.skip(browserName !== "chromium", "Touch input via CDP");
    await page.goto("/");
    const room = page.locator("[data-opening]");
    const cdp = await page.context().newCDPSession(page);
    const swipe = async (dx: number, dy: number) => {
      const box = (await room.locator(".record-art").boundingBox())!;
      const point = (i: number) => ({ x: box.x + box.width / 2 + dx * i, y: box.y + box.height / 2 + dy * i });
      await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [point(0)] });
      for (let i = 1; i <= 5; i++) {
        await cdp.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [point(i)] });
      }
      await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    };
    await swipe(-22, 0);
    await expect(room.locator(".pick").nth(1)).toHaveAttribute("aria-current", "true");
    await expect(room).toHaveAttribute("data-words", "");
    await swipe(0, -25);
    await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(45);
    await expect(room.locator(".pick").nth(1)).toHaveAttribute("aria-current", "true");
  });
});

import { expect, test, type Page } from "@playwright/test";
import { demoStart, songs } from "../src/data/songs";
import { currentLineIndex, lyricsSource } from "../src/demo/player";
import { laidOut, wake, withoutLyrics } from "./helpers";

// Lyrics, up close (Lyrics.astro): the lyric card large, on the page's one player. Its lines
// follow the song (src/demo/follow.ts), a click on one seeks there and plays, the wheel or a
// finger moves them for a while, and its licence credit sits under them.
test.use({ viewport: { width: 1440, height: 900 } });

const sec = (page: Page) => page.locator("#lyrics");
const card = (page: Page) => sec(page).locator("[data-piece='lyrics']");
const view = (page: Page) => card(page).locator("[data-lc-view]");
const lines = (page: Page) => card(page).locator("[data-lc-lines]");
const shift = (page: Page) => lines(page).evaluate((el) => new DOMMatrixReadOnly(getComputedStyle(el).transform).m42);
const current = (page: Page) => lines(page).locator('.lc-line[data-state="current"]');
/** The song every player starts on, and two of its lines a little later (the chorus's tail, sung
 *  twice: a line's words repeat in the song, so it's found by its time). */
const opening = songs.find((s) => s.id === demoStart.songId)!;
const startLine = currentLineIndex(opening, demoStart.positionMs);
const [lateLine, lastLine] = [opening.lyrics[startLine + 5], opening.lyrics[startLine + 7]];
const lineAt = (page: Page, l: { atMs: number }) => lines(page).locator(`.lc-line[data-at="${l.atMs}"]`);

const esc = (t: string) => t.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

async function open(page: Page) {
  await page.route("**/music/**", (r) => r.abort());
  await page.goto("/");
  // Once the sections above have their heights: one laid out later would push the card out of
  // view, where it waits to show a song change until it is seen again.
  await laidOut(page);
  await sec(page).scrollIntoViewIfNeeded();
  await page.waitForTimeout(300);
}

test("the card shows the song playing on the page, its line marked", async ({ page }) => {
  await open(page);
  const song = songs.find((s) => s.id === demoStart.songId)!;
  await expect(sec(page).locator("[data-piece='now'] [data-bind='title']")).toHaveText(song.title);
  await expect(current(page).locator(".jp")).toHaveText(song.lyrics[currentLineIndex(song, demoStart.positionMs)].line);
  await expect(current(page)).toHaveAttribute("aria-current", "true");
});

test("a click on a line seeks there and plays, here and in the window", async ({ page }) => {
  await open(page);
  const line = lineAt(page, lateLine);
  await line.click();
  await expect(page.locator("html")).toHaveAttribute("data-playing", "true");
  await expect(line).toHaveAttribute("aria-current", "true");
  // The window, out of view, holds its lines still; back in view, it shows the same line.
  await page.locator("#app").evaluate((el) => el.scrollIntoView());
  // (The clip may have moved it on a line by then.)
  const next = opening.lyrics[opening.lyrics.indexOf(lateLine) + 1].line;
  await expect(page.locator('[data-window] .line[data-state="current"]').first()).toHaveText(new RegExp(`${esc(lateLine.line)}|${esc(next)}`));
});

test("the lines follow the song: the line sung a third of the way down", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await open(page);
  await lineAt(page, lastLine).click();
  await expect(lineAt(page, lastLine)).toHaveAttribute("aria-current", "true");
  const target = await current(page).evaluate((b) => {
    const li = b.parentElement!;
    const list = li.parentElement!;
    const h = list.parentElement!.clientHeight;
    return -Math.min(Math.max(0, li.offsetTop + li.offsetHeight / 2 - h / 3), Math.max(0, list.offsetHeight - h));
  });
  await expect.poll(() => shift(page)).toBeCloseTo(target, 0);
});

test("with reduced motion the lines change place without gliding", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await open(page);
  expect(await lines(page).evaluate((el) => getComputedStyle(el).transitionDuration)).toMatch(/^0s/);
});

test("its credit names whose lyrics they are and sits under the lines, never over them", async ({ page }) => {
  for (const width of [1440, 390]) {
    await page.setViewportSize({ width, height: 844 });
    await open(page);
    const source = card(page).locator("[data-lc-source]");
    await expect(source).toHaveText(lyricsSource(opening));
    const [v, s] = [(await view(page).boundingBox())!, (await source.boundingBox())!];
    expect(v.y + v.height, `${width}`).toBeLessThanOrEqual(s.y + 0.5);
  }
});

test("a song without lyrics says so, and offers the ones that have them", async ({ page }) => {
  // A song of the set without lyrics, or one made so (a set where every song has them).
  const bare = songs.find((s) => s.lyrics.length === 0) ?? songs[4];
  if (bare.lyrics.length) await withoutLyrics(page, bare.id);
  const offered = songs.filter((s) => s.lyrics.length > 0 && s !== bare).at(-1)!;
  await open(page);
  const heights = () => page.evaluate(() => ["#lyrics", "#lyrics .lyric-card"].map((s) => document.querySelector<HTMLElement>(s)!.offsetHeight));
  const [section, tall] = await heights();
  await page.evaluate((id) => document.querySelector<HTMLElement>(`#fly-song [data-song='${id}']`)!.click(), bare.id);
  await expect(card(page)).toHaveAttribute("data-has-lyrics", "false");
  await expect(card(page)).toContainText("No lyrics for this song");
  const offer = sec(page).locator(".no-lyr");
  await expect(offer).toBeVisible();
  // The card is as tall as that, the songs on it, and the page below stays where it was.
  const [now, short] = await heights();
  expect(now).toBe(section);
  expect(short).toBeLessThan(tall * 0.6);
  const [on, songsBox] = [(await card(page).boundingBox())!, (await offer.getByRole("list").boundingBox())!];
  expect(songsBox.y).toBeGreaterThan(on.y);
  expect(songsBox.y + songsBox.height).toBeLessThan(on.y + on.height);
  await offer.getByRole("button", { name: offered.title }).click();
  await expect(card(page)).toHaveAttribute("data-has-lyrics", "true");
  await expect(offer).toBeHidden();
  await expect(sec(page).locator("[data-piece='now'] [data-bind='title']")).toHaveText(offered.title);
});

test.describe("moving the lines by hand", () => {
  async function pointAt(page: Page) {
    await open(page);
    await page.evaluate(() => (document.body.style.paddingBottom = "2000px"));
    await view(page).evaluate((el) => el.scrollIntoView({ block: "center", behavior: "instant" }));
    await lines(page).locator(".lc-line").first().evaluate((b: HTMLElement) => b.click());
    await page.waitForTimeout(700);
    const box = (await view(page).boundingBox())!;
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.waitForTimeout(400);
  }

  /** From now on every place the lines are drawn at, as the frames come: a test asks for them later, however
   *  long that takes. */
  const drawnAt = async (page: Page) => {
    await lines(page).evaluate((el) => {
      const at: number[] = ((window as unknown as { at: number[] }).at = []);
      const look = () => {
        const y = Math.round(new DOMMatrixReadOnly(getComputedStyle(el).transform).m42 * 10) / 10;
        if (at.at(-1) !== y) at.push(y);
        requestAnimationFrame(look);
      };
      look();
    });
    return () => page.evaluate(() => (window as unknown as { at: number[] }).at);
  };

  test("the wheel over the card moves the lines, not the page, then they come back to the line sung", async ({ page }) => {
    await pointAt(page);
    const resting = await shift(page);
    const pageY = await page.evaluate(() => scrollY);
    await page.mouse.wheel(0, 240);
    await expect.poll(() => shift(page)).toBeLessThan(resting - 180);
    expect(await page.evaluate(() => scrollY)).toBe(pageY);
    await expect.poll(() => shift(page), { timeout: 9000 }).toBeCloseTo(resting, 0);
  });

  test("a notch glides over several frames; a trackpad's fine deltas move 1:1", async ({ page }) => {
    await pointAt(page);
    const resting = await shift(page);
    const glide = await drawnAt(page);
    await page.mouse.wheel(0, 120);
    await expect.poll(() => shift(page)).toBeCloseTo(resting - 120, 0);
    // On the way at several places, none of them a leap (a frame's share is 40 % of what is left at the most), and
    // never back.
    const way = await glide();
    expect(way.length).toBeGreaterThan(4);
    for (const [i, y] of way.slice(1).entries()) {
      expect(y).toBeLessThan(way[i]);
      expect(way[i] - y).toBeLessThan(60);
    }
    await page.waitForTimeout(300);
    const at = await shift(page);
    const step = await drawnAt(page);
    await page.mouse.wheel(0, 7.5);
    await expect.poll(() => shift(page)).toBeCloseTo(at - 7.5, 1);
    expect(await step()).toHaveLength(2);
  });

  test.describe("with reduced motion", () => {
    test.use({ reducedMotion: "reduce" });
    test("a notch steps the lines at once", async ({ page }) => {
      await pointAt(page);
      const resting = await shift(page);
      const step = await drawnAt(page);
      await page.mouse.wheel(0, 120);
      await expect.poll(() => shift(page)).toBeCloseTo(resting - 120, 0);
      expect(await step()).toHaveLength(2);
    });
  });
});

test("the lyrics in the Make it yours window glide too", async ({ page }) => {
  await page.goto("/");
  // Every section at its real height first (on a fresh load they are laid out one by one,
  // release.ts): a section above still taking its height after the jump pushed the window off
  // the screen, and the wheel then scrolled the page instead of its lines.
  await laidOut(page);
  const p = page.locator("#replica-yours [data-lyrics]");
  await p.evaluate((el) => el.scrollIntoView({ block: "center", behavior: "instant" }));
  await page.locator("#replica-yours .line").first().evaluate((b: HTMLElement) => b.click());
  await page.waitForTimeout(700);
  const box = (await p.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  // A moment for the browser to know what is under the pointer after the jump there.
  await page.waitForTimeout(400);
  const before = await page.locator("#replica-yours [data-lines]").evaluate((el) => new DOMMatrixReadOnly(getComputedStyle(el).transform).m42);
  await page.mouse.wheel(0, 120);
  await expect
    .poll(() => page.locator("#replica-yours [data-lines]").evaluate((el) => new DOMMatrixReadOnly(getComputedStyle(el).transform).m42))
    .toBeLessThan(before - 40);
});

for (const [w, h] of [[761, 844], [1024, 768]] as const) {
  test(`Arrow down onto a line out of sight brings it into the card's view (${w}x${h})`, async ({ page }) => {
    await page.setViewportSize({ width: w, height: h });
    await open(page);
    const all = lines(page).locator(".lc-line");
    const n = await all.count();
    await all.first().focus();
    for (let i = 0; i < n; i++) {
      if (i) await page.keyboard.press("ArrowDown");
      await expect(all.nth(i)).toBeFocused();
      // The line's middle comes to show inside the card's view.
      const seen = () => all.nth(i).evaluate((el) => {
        const v = el.closest("[data-lc-view]")!.getBoundingClientRect();
        const r = el.getBoundingClientRect();
        const y = (r.top + r.bottom) / 2;
        return y > v.top && y < v.bottom;
      });
      await expect.poll(seen, `line ${i + 1}`).toBe(true);
    }
  });
}

test("the card keeps one stop while reading, playing and crossing the phone breakpoint", async ({ page }) => {
  await open(page);
  const list = lines(page);
  const all = list.locator(".lc-line");
  const stop = list.locator('[tabindex="0"]');
  for (const width of [1440, 390, 1440]) {
    await page.setViewportSize({ width, height: 900 });
    await view(page).evaluate((el) => el.scrollIntoView({ block: "center" }));
    await expect(stop).toHaveAttribute("aria-current", "true");
    await current(page).focus();
    await page.keyboard.press("Home");
    await expect(all.first()).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(all.nth(1)).toBeFocused();
    await page.keyboard.press("ArrowUp");
    await expect(stop).toBeFocused();
    await expect(all.first()).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(list.locator(":focus")).toHaveCount(0);
    await page.keyboard.press("Shift+Tab");
    await expect(current(page)).toBeFocused();
    await page.keyboard.press("Tab");
  }
  await current(page).press("Space");
  await expect(page.locator("html")).toHaveAttribute("data-playing", "true");
  await page.keyboard.press("End");
  await expect(all.last()).toBeFocused();
  await expect(current(page)).not.toHaveAttribute("tabindex", "0");
  await page.waitForTimeout(5600); // Longer than the wheel's hold. Focus still owns the lines.
  await expect(stop).toBeFocused();
  await expect(all.last()).toBeInViewport();
  await page.keyboard.press("Tab");
  await expect(stop).toHaveAttribute("aria-current", "true");
});

test("both sets of lines in the app take one stop and play only on activation", async ({ page }) => {
  await page.route("**/music/**", (r) => r.abort());
  await page.goto("/#app");
  await wake(page);
  const app = page.locator("[data-window] [data-replica]");
  for (const selector of ["[data-lines]", "[data-side-lines]"]) {
    if (selector === "[data-side-lines]") {
      await app.locator(".lyrics-pill").press("Enter");
      await app.getByRole("tab", { name: "Lyrics" }).press("Enter");
    }
    const list = app.locator(selector);
    const stop = list.locator('[tabindex="0"]');
    await expect(stop).toHaveAttribute("aria-current", "true");
    await stop.focus();
    const y = await page.evaluate(() => scrollY);
    await page.keyboard.press("End");
    await expect(list.locator("button").last()).toBeFocused();
    await page.keyboard.press("Home");
    await page.keyboard.press("ArrowDown");
    await expect(list.locator("button").nth(1)).toBeFocused();
    expect(await page.evaluate(() => scrollY)).toBe(y);
    await expect(page.locator("html")).not.toHaveAttribute("data-playing", "true");
    await page.keyboard.press("Enter");
    await expect(page.locator("html")).toHaveAttribute("data-playing", "true");
    await expect(stop).toHaveAttribute("aria-current", "true");
    await page.keyboard.press("Tab");
    await expect(list.locator(":focus")).toHaveCount(0);
    await app.locator(".bar [data-act=toggle]").press("Enter");
  }
});

test("Tab into the card once the song has moved on: the page comes along to the line", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await open(page);
  // The first line lies clipped above the lines' view, and that view starts just under the window.
  await view(page).evaluate((el) => scrollBy({ top: el.getBoundingClientRect().top - innerHeight - 40, behavior: "instant" }));
  const first = lines(page).locator(".lc-line").first();
  await expect.poll(() => first.evaluate((el) => el.getBoundingClientRect().bottom - innerHeight)).toBeLessThan(0);
  await page.keyboard.press("Shift"); // the keyboard is in use
  await first.focus();
  await expect(first).toBeInViewport({ ratio: 0.9 });
});

test("on a phone the card is one stop, the line being sung and in view, and every line is in the sheet after it", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await open(page);
  const all = lines(page).locator(".lc-line");
  await expect(all.and(page.locator('[tabindex="0"]'))).toHaveCount(1);
  await current(page).focus();
  await expect(current(page)).toHaveAttribute("tabindex", "0");
  await expect.poll(() => current(page).evaluate((el) => {
    const v = el.closest("[data-lc-view]")!.getBoundingClientRect();
    const r = el.getBoundingClientRect();
    return r.top >= v.top && r.bottom <= v.bottom;
  })).toBe(true);
  // The next stops are past the lines (the song's credit), then the row that opens them all.
  const every = sec(page).locator("[data-detail=lyrics]");
  for (let i = 0; i < 8 && !(await every.evaluate((el) => el === document.activeElement)); i++) {
    await page.keyboard.press("Tab");
    expect(await lines(page).evaluate((el) => el.contains(document.activeElement)), `Tab ${i + 1}`).toBe(false);
  }
  await expect(every).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: opening.title }).getByRole("button", { name: /^Play from / })).toHaveCount(await all.count());
  const cues = page.getByRole("dialog").locator(".cue");
  const stop = cues.and(page.locator('[tabindex="0"]'));
  await expect(stop).toHaveAttribute("aria-current", "true");
  await stop.press("End");
  await expect(cues.last()).toBeFocused();
  await expect(cues.last()).toBeInViewport();
  await page.keyboard.press("ArrowUp");
  await expect(cues.nth(-2)).toBeFocused();
  await page.keyboard.press("Home");
  await expect(cues.first()).toBeFocused();
  await page.keyboard.press("Space");
  await expect(every).toBeFocused();
  await expect(page.locator("html")).toHaveAttribute("data-playing", "true");
});

test.describe("the app's lyric options beside the card", () => {
  const opts = (page: Page) => sec(page).locator("[data-lyr-opts]");
  const song = songs.find((s) => s.id === demoStart.songId)!;

  test("Text size makes the lines larger, the line sung still in view", async ({ page }) => {
    await open(page);
    const size = () => current(page).evaluate((el) => parseFloat(getComputedStyle(el).fontSize));
    const medium = await size();
    await opts(page).getByRole("button", { name: "Large" }).click();
    await expect(opts(page).getByRole("button", { name: "Large" })).toHaveAttribute("aria-pressed", "true");
    expect(await size()).toBeGreaterThan(medium * 1.15);
    await expect.poll(() => current(page).evaluate((el) => {
      const v = el.closest("[data-lc-view]")!.getBoundingClientRect();
      const r = el.getBoundingClientRect();
      return r.top >= v.top && r.bottom <= v.bottom;
    })).toBe(true);
  });

  test("Timing moves which line is lit, says by how much, and Reset puts it back; nothing plays", async ({ page }) => {
    await open(page);
    const later = opts(page).getByRole("button", { name: "Lines half a second later" });
    for (let i = 0; i < 4; i++) await later.click();
    await expect(opts(page).locator("[data-lo-timing]")).toHaveText("2 s later");
    await expect(card(page).locator("[data-lc-source]")).toHaveText(`${lyricsSource(song)} · 2 s later for this song`);
    await expect(current(page).locator(".jp")).toHaveText(song.lyrics[currentLineIndex(song, demoStart.positionMs - 2000)].line);
    await opts(page).getByRole("button", { name: "Reset" }).click();
    await expect(opts(page).locator("[data-lo-timing]")).toHaveText("On time");
    await expect(current(page).locator(".jp")).toHaveText(song.lyrics[currentLineIndex(song, demoStart.positionMs)].line);
    await expect(page.locator("html")).not.toHaveAttribute("data-playing", "true");
  });

  test("Desktop lyrics shows the line sung on a strip; Show lyrics off takes the lyrics away here and in the window", async ({ page }) => {
    await open(page);
    const strip = sec(page).locator("[data-strip]");
    await expect(strip).toBeHidden();
    await opts(page).getByRole("switch", { name: "Desktop lyrics" }).click();
    await expect(strip).toBeVisible();
    await expect(strip.locator("[data-st-now] .st-line")).toHaveText(await current(page).locator(".jp").innerText());
    await opts(page).getByRole("switch", { name: "Show lyrics" }).click();
    await expect(card(page)).toHaveAttribute("data-off", "");
    await expect(strip).toBeHidden();
    await expect(view(page)).toBeHidden();
    await expect(card(page).locator(".lc-off-title")).toHaveText(song.title);
    await expect(page.locator("[data-replica]").first()).toHaveAttribute("data-lyrics-on", "false");
    await expect(opts(page).getByRole("button", { name: "Large" })).toBeDisabled();
    await expect(page.locator("html")).not.toHaveAttribute("data-playing", "true");
  });
});

for (const [width, height] of [[1024, 768], [1079, 700], [800, 600], [1080, 700], [1920, 1080]])
  test(`${width} x ${height}: the Desktop lyrics strip is in sight of the switch that brings it, clear of the site's bar`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await open(page);
    const toggle = sec(page).getByRole("switch", { name: "Desktop lyrics" });
    await toggle.evaluate((el) => el.scrollIntoView({ block: "center", behavior: "instant" }));
    await toggle.click();
    const strip = sec(page).locator("[data-strip]");
    await expect(strip).toBeInViewport({ ratio: 1 });
    const [s, bar, t] = await Promise.all([strip.boundingBox(), page.locator("[data-site-bar]").boundingBox(), toggle.boundingBox()]);
    expect(s!.y).toBeGreaterThan(bar!.y + bar!.height);
    // (Beside the card, the options have it next to them.)
    if (width < 1080) expect(s!.y).toBeGreaterThan(t!.y + t!.height);
  });

import { expect, test, type Page } from "@playwright/test";
import { demoStart, songs } from "../src/data/songs";
import { currentLineIndex, lyricsSource } from "../src/demo/player";
import { laidOut, withoutLyrics } from "./helpers";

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
  await page.evaluate((id) => document.querySelector<HTMLElement>(`#fly-song [data-song='${id}']`)!.click(), bare.id);
  await expect(card(page)).toHaveAttribute("data-has-lyrics", "false");
  await expect(card(page)).toContainText("No lyrics for this song");
  const offer = sec(page).locator(".no-lyr");
  await expect(offer).toBeVisible();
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
    await page.mouse.wheel(0, 120);
    expect(await shift(page)).toBeGreaterThan(resting - 100);
    await expect.poll(() => shift(page)).toBeCloseTo(resting - 120, 0);
    await page.waitForTimeout(300);
    const at = await shift(page);
    await page.mouse.wheel(0, 7.5);
    expect(await shift(page)).toBeCloseTo(at - 7.5, 1);
  });

  test.describe("with reduced motion", () => {
    test.use({ reducedMotion: "reduce" });
    test("a notch steps the lines at once", async ({ page }) => {
      await pointAt(page);
      const resting = await shift(page);
      await page.mouse.wheel(0, 120);
      expect(await shift(page)).toBeCloseTo(resting - 120, 0);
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

for (const [w, h] of [[1024, 768], [390, 844]] as const) {
  test(`Tab onto a line out of sight brings it into the card's view (${w}x${h})`, async ({ page }) => {
    await page.setViewportSize({ width: w, height: h });
    await open(page);
    const all = lines(page).locator(".lc-line");
    const n = await all.count();
    await all.first().focus();
    for (let i = 0; i < n; i++) {
      if (i) await page.keyboard.press("Tab");
      await expect(all.nth(i)).toBeFocused();
      await page.waitForTimeout(450);
      // The line's middle shows inside the card's view.
      const seen = await all.nth(i).evaluate((el) => {
        const v = el.closest("[data-lc-view]")!.getBoundingClientRect();
        const r = el.getBoundingClientRect();
        const y = (r.top + r.bottom) / 2;
        return y > v.top && y < v.bottom;
      });
      expect(seen, `line ${i + 1}`).toBe(true);
    }
  });
}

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

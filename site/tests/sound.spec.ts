import { existsSync, readdirSync } from "node:fs";
import { expect, test, type Page } from "@playwright/test";
import { songs } from "../src/data/songs";

// The demo's songs are from the film Cosmic Princess Kaguya! and aren't ours to share as sound:
// the demo plays silently. Nothing loads under /music/, no audio element ever starts, the Sound
// switch stays hidden, and the playing song's credit sits by the controls.

/** Records every audio element the page plays, so a test can ask whether it's sounding. */
async function watchAudio(page: Page) {
  await page.addInitScript(() => {
    const w = window as unknown as { __audio: HTMLMediaElement[] };
    w.__audio = [];
    const play = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = function (this: HTMLMediaElement) {
      if (!w.__audio.includes(this)) w.__audio.push(this);
      return play.call(this);
    };
  });
}
const sounding = (page: Page) =>
  page.evaluate(() => (window as unknown as { __audio: HTMLMediaElement[] }).__audio.some((a) => !a.paused));

function musicRequests(page: Page) {
  const urls: string[] = [];
  page.on("request", (r) => {
    if (new URL(r.url()).pathname.startsWith("/music/")) urls.push(new URL(r.url()).pathname);
  });
  return urls;
}

const heroPlay = (page: Page) => page.locator("[data-window] .bar .fp-play").first();
const heroCredit = (page: Page) => page.locator("[data-stage] [data-credit]");

test("nothing under /music/ loads before the first press of play, even scrolling the whole page", async ({ page }) => {
  const music = musicRequests(page);
  await page.goto("/");
  await page.evaluate(async () => {
    for (let y = 0; y < document.body.scrollHeight; y += innerHeight / 2) {
      scrollTo({ top: y, behavior: "instant" });
      await new Promise((r) => setTimeout(r, 30));
    }
  });
  await page.waitForTimeout(300);
  expect(music).toEqual([]);
});

test("pressing play plays silently: the clock runs, no clip loads, and the Sound switch stays hidden", async ({ page }) => {
  await watchAudio(page);
  const music = musicRequests(page);
  await page.goto("/");
  const first = songs[0];
  await expect(heroCredit(page)).toBeVisible();
  await expect(heroCredit(page)).toContainText(`“${first.title}” by ${first.artist}`);
  await expect(heroCredit(page)).toContainText("from Cosmic Princess Kaguya!");
  await expect(heroCredit(page)).toContainText("belongs to its owners");
  await heroPlay(page).click();
  await expect(page.locator("[data-window] [data-replica]")).toHaveAttribute("data-playing", "true");
  const time = page.locator("[data-window] [data-replica] [data-bar-time]");
  const before = await time.textContent();
  await expect.poll(() => time.textContent(), { timeout: 3000 }).not.toBe(before);
  expect(await sounding(page)).toBe(false);
  expect(music).toEqual([]);
  await expect(page.locator("[data-stage] [data-sound]")).toBeHidden();
  // Another song: its credit.
  await page.locator("[data-window] [data-replica]").getByRole("button", { name: "Next", exact: true }).click();
  await expect(heroCredit(page)).toContainText(`“${songs[1].title}” by ${songs[1].artist}`);
  expect(music).toEqual([]);
});

test("a hidden tab pauses the demo", async ({ page }) => {
  await page.goto("/");
  await heroPlay(page).click();
  await expect(page.locator("[data-window] [data-replica]")).toHaveAttribute("data-playing", "true");
  await page.evaluate(() => {
    Object.defineProperty(document, "visibilityState", { value: "hidden", configurable: true });
    Object.defineProperty(document, "hidden", { value: true, configurable: true });
    document.dispatchEvent(new Event("visibilitychange"));
  });
  await expect(page.locator("[data-window] [data-replica]")).toHaveAttribute("data-playing", "false");
});

test("scrolling on down the page keeps the song playing, as the app plays on in the tray", async ({ page }) => {
  await watchAudio(page);
  await page.goto("/");
  await heroPlay(page).click();
  await page.locator("#download").scrollIntoViewIfNeeded();
  await page.waitForTimeout(400);
  await expect(page.locator("[data-window] [data-replica]")).toHaveAttribute("data-playing", "true");
});

test("the credits page names all six songs, the film, and whose they are", async ({ page }) => {
  await page.goto("/credits");
  const credits = page.locator("[data-music-credits]");
  for (const s of songs) {
    await expect(credits.locator(`#${s.id}`), s.title).toContainText(`“${s.title}”`);
    await expect(credits.locator(`#${s.id}`), s.title).toContainText(s.artist);
  }
  await expect(credits).toContainText("Cosmic Princess Kaguya!");
  await expect(credits).toContainText("Songs and covers belong to their owners; featherplay isn’t connected with them.");
  await expect(credits.locator('a[href="https://lrclib.net/"]')).toHaveCount(1);
});

test("the built site ships no sound: no clips, no raw downloads, no unused lyrics", () => {
  const dist = new URL("../dist/", import.meta.url);
  expect(existsSync(dist)).toBe(true);
  const all = readdirSync(dist, { recursive: true }).map(String);
  expect(all.filter((f) => /raw|unused|novox|\.mp3$|\.flac$|\.wav$|\.m4a$|\.webm$|\.lrc$/i.test(f))).toEqual([]);
  expect(existsSync(new URL("music/", dist))).toBe(false);
});

test("every player carries the same line, the (hidden) sound switch then the credit", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/");
  const lines = page.locator("[data-now-playing]");
  // The first screen's player; the other players on the page share its song.
  await expect(lines).toHaveCount(1);
  for (const line of await lines.all()) {
    await expect(line.locator("[data-sound]")).toHaveCount(1);
    await expect(line.locator("[data-credit]")).toHaveCount(1);
  }
});

for (const theme of ["dark", "light"]) {
  test(`every credit line's separators show, with the same gap either side, at any width (${theme})`, async ({ page }) => {
    await page.addInitScript((t) => localStorage.setItem("fp-theme", t), theme);
    for (const width of [390, 1560]) {
      await page.setViewportSize({ width, height: 900 });
      await page.goto("/");
      for (const credit of await page.locator("[data-credit]").all()) {
        const dots = await credit.evaluate((el) =>
          [...el.querySelectorAll<HTMLElement>(".dot")].map((dot) => {
            const box = dot.getBoundingClientRect();
            // The part before's last line box (a long title and artist may wrap inside it).
            const rects = dot.previousElementSibling!.getClientRects();
            const before = rects[rects.length - 1];
            // The next visible part (past the comma for screen readers and the <wbr>).
            let next = dot.nextElementSibling!;
            while (next.tagName === "WBR" || next.classList.contains("visually-hidden")) next = next.nextElementSibling!;
            // Its first line box (it may wrap inside itself).
            const after = next.getClientRects()[0];
            const style = getComputedStyle(dot);
            return {
              text: dot.textContent,
              opacity: Number(style.opacity),
              colour: style.color === getComputedStyle(el).color,
              before: box.left - before.right,
              // Only when the next part is on the same line (a line may end with a separator).
              after: Math.abs(after.top - box.top) < 4 ? after.left - box.right : null,
            };
          }),
        );
        expect(dots.length).toBeGreaterThanOrEqual(2);
        // At least one gap after a dot is measured on every line that doesn't wrap at it.
        expect(dots.some((dot) => dot.after !== null)).toBe(true);
        for (const dot of dots) {
          expect(dot.text).toBe("·");
          expect(dot.colour).toBe(true);
          expect(dot.opacity).toBeGreaterThan(0.6);
          expect(dot.before).toBeGreaterThan(3);
          if (dot.after !== null) expect(Math.abs(dot.after - dot.before)).toBeLessThan(1);
        }
      }
    }
  });
}

// The owner's rule: nothing plays by default. Sound starts only from the visitor's own press.
test("nothing plays on its own: not on load, not through a whole scroll down and back, and no clip is even asked for", async ({ page }) => {
  test.setTimeout(60_000);
  const asked: string[] = [];
  page.on("request", (r) => {
    if (new URL(r.url()).pathname.startsWith("/music/")) asked.push(r.url());
  });
  const playing = () => page.evaluate(() => [...document.querySelectorAll("audio, video")].filter((m) => !(m as HTMLMediaElement).paused).length);
  await page.goto("/");
  await page.waitForTimeout(1500);
  expect(await playing()).toBe(0);
  await expect(page.locator("html")).not.toHaveAttribute("data-playing", "true");
  // Down the whole page a screen at a time, the story's holds and every section on the way, and
  // back up to the top.
  const height = await page.evaluate(() => document.documentElement.scrollHeight);
  for (let y = 0; y <= height; y += 600) {
    await page.mouse.wheel(0, 600);
    await page.waitForTimeout(120);
  }
  await page.waitForTimeout(800);
  expect(await playing()).toBe(0);
  for (let y = height; y > 0; y -= 1200) {
    await page.mouse.wheel(0, -1200);
    await page.waitForTimeout(100);
  }
  await page.evaluate(() => scrollTo(0, 0));
  await page.waitForTimeout(1200);
  expect(await playing()).toBe(0);
  await expect(page.locator("html")).not.toHaveAttribute("data-playing", "true");
  expect(asked).toEqual([]);
});

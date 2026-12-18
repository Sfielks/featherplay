import { existsSync, readdirSync, readFileSync } from "node:fs";
import { expect, test, type Page } from "@playwright/test";
import { songs } from "../src/data/songs";
import { setClips } from "../scripts/song-set.mjs";

// The demo plays tracks under free licences, whole (the free song set, the default):
// nothing loads until the visitor presses play, the clock and the lyrics keep to what's heard,
// the playing song's credit sits by the controls, and the sound stops with the clock when the
// tab is hidden. The film's set (cpk) is silent and ships no sound.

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
/** Loaded, playing and past its first placement. */
const underWay = (page: Page) =>
  page.evaluate(() => {
    const a = (window as unknown as { __audio: HTMLMediaElement[] }).__audio[0];
    return !!a && !a.paused && a.readyState >= 3 && !a.seeking && a.currentTime > 0;
  });

function musicRequests(page: Page) {
  const urls: string[] = [];
  page.on("request", (r) => {
    if (new URL(r.url()).pathname.startsWith("/music/")) urls.push(new URL(r.url()).pathname);
  });
  return urls;
}

const heroPlay = (page: Page) => page.locator("[data-window] .bar .fp-play").first();
const heroCredit = (page: Page) => page.locator("[data-stage] [data-credit]");

/** The clip's place (ms) and the window's highlighted line: its time and the next line's. */
const clipAndLine = (page: Page) =>
  page.evaluate(() => {
    const a = (window as unknown as { __audio: HTMLMediaElement[] }).__audio[0];
    const lines = [...document.querySelectorAll<HTMLElement>("[data-window] [data-lyrics] .line[data-at]")];
    const i = lines.findIndex((l) => l.dataset.state === "current");
    return {
      clipMs: a.currentTime * 1000,
      lineAt: i < 0 ? -1 : Number(lines[i].dataset.at),
      nextAt: i + 1 < lines.length ? Number(lines[i + 1].dataset.at) : Infinity,
    };
  });
/** The highlighted line is the one the clip is in (a step of the clock either side). */
async function lineFollowsClip(page: Page) {
  await expect
    .poll(async () => {
      const { clipMs, lineAt, nextAt } = await clipAndLine(page);
      return lineAt >= 0 && lineAt <= clipMs + 300 && nextAt > clipMs - 300;
    })
    .toBe(true);
}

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
  expect(await page.locator("audio").count()).toBe(0);
});

test("pressing play loads the song's clip, and its credit sits by the controls", async ({ page }) => {
  await watchAudio(page);
  const music = musicRequests(page);
  await page.goto("/");
  const first = songs[0];
  // The credit is there for the loaded song from the start: title, artist, site, licence.
  await expect(heroCredit(page)).toBeVisible();
  await expect(heroCredit(page)).toContainText(`“${first.title}” by ${first.artist}`);
  for (const part of first.credit.flat()) {
    if (typeof part === "object" && part.href) await expect(heroCredit(page).getByRole("link", { name: part.text })).toHaveAttribute("href", part.href);
  }
  await heroPlay(page).click();
  await expect.poll(() => music).toContain(first.clip!.opus);
  await expect.poll(() => sounding(page)).toBe(true);
  // The sound switch is on, and mutes.
  const sound = page.locator("[data-stage] [data-sound]");
  await expect(sound).toBeVisible();
  await expect(sound).toHaveAttribute("aria-pressed", "true");

  // Another song: its clip, its credit.
  await page.locator("[data-window] [data-replica]").getByRole("button", { name: "Next", exact: true }).click();
  const second = songs[1];
  await expect.poll(() => music).toContain(second.clip!.opus);
  await expect(heroCredit(page)).toContainText(`“${second.title}” by ${second.artist}`);
  // Only the playing song's clip loads, never the others.
  expect(music.every((u) => u === first.clip!.opus || u === second.clip!.opus)).toBe(true);
});

test("the Sound switch mutes and unmutes the clip", async ({ page }) => {
  await watchAudio(page);
  await page.goto("/");
  await heroPlay(page).click();
  const sound = page.locator("[data-stage] [data-sound]");
  // One icon at a time: the speaker while on, the struck speaker while muted.
  await expect(sound.locator("svg:visible")).toHaveCount(1);
  await sound.click();
  await expect(sound).toHaveAttribute("aria-pressed", "false");
  await expect(sound.locator("svg:visible")).toHaveCount(1);
  await expect.poll(() => page.evaluate(() => (window as unknown as { __audio: HTMLMediaElement[] }).__audio[0]?.muted)).toBe(true);
  await sound.click();
  await expect(sound).toHaveAttribute("aria-pressed", "true");
  await expect.poll(() => page.evaluate(() => (window as unknown as { __audio: HTMLMediaElement[] }).__audio[0]?.muted)).toBe(false);
});

test("the media keys' note asks for play first, for the sound while muted, then for the visitor's own keys", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await watchAudio(page);
  await page.goto("/");
  const stage = page.locator("#kept [data-keys-stage]");
  await expect(stage).toHaveAttribute("data-idle", "");
  await heroPlay(page).click();
  await expect.poll(() => underWay(page)).toBe(true);
  await expect(stage).not.toHaveAttribute("data-idle");
  await page.locator("[data-stage] [data-sound]").click();
  await expect(stage).toHaveAttribute("data-idle", "muted");
  await stage.scrollIntoViewIfNeeded();
  await expect(stage.locator(".n-keys-muted")).toBeVisible();
  await expect(stage.locator(".n-keys-first")).toBeHidden();
  await expect(stage.locator(".n-keys-own")).toBeHidden();
});

test("the lyric line follows the clip's time, from the start and after a seek", async ({ page }) => {
  await watchAudio(page);
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/");
  await heroPlay(page).click();
  await expect.poll(() => underWay(page)).toBe(true);
  await lineFollowsClip(page);
  // A click on a later line seeks there: the clip moves, and the line stays the clip's.
  const target = page.locator("[data-window] [data-lyrics] .line[data-at]").nth(8);
  const at = Number(await target.getAttribute("data-at"));
  await target.evaluate((b: HTMLElement) => b.click());
  await expect.poll(async () => (await clipAndLine(page)).clipMs).toBeGreaterThanOrEqual(at);
  await expect.poll(() => underWay(page)).toBe(true);
  await lineFollowsClip(page);
  await page.waitForTimeout(1500);
  await lineFollowsClip(page);
});

/** Seeks the window's player with its seek bar, as a drag there would. */
const seekTo = (page: Page, ms: number) =>
  page.locator("[data-window] [data-seek]").evaluate((el: HTMLInputElement, v) => {
    el.value = String(v);
    el.dispatchEvent(new Event("input", { bubbles: true }));
  }, ms);
const playingSrc = (page: Page) =>
  page.evaluate(() => new URL((window as unknown as { __audio: HTMLMediaElement[] }).__audio[0]?.currentSrc || "about:blank").pathname);

test("a seek late in the song moves the sound there, and the line keeps to it", async ({ page }) => {
  await watchAudio(page);
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/");
  await heroPlay(page).click();
  await expect.poll(() => underWay(page)).toBe(true);
  const first = songs[0];
  // Into the song's last chorus, far past where the old clip ended.
  const late = first.lyrics.at(-3)!.atMs - 1000;
  await seekTo(page, late);
  await expect.poll(async () => (await clipAndLine(page)).clipMs).toBeGreaterThanOrEqual(Math.floor(late / 1000) * 1000);
  await expect.poll(() => underWay(page)).toBe(true);
  await lineFollowsClip(page);
  await page.waitForTimeout(2500);
  await lineFollowsClip(page);
  // The bar's time says where the sound is, of the song's whole length.
  await expect(page.locator("[data-window] [data-bar-duration]")).toHaveText(/^4:1\d$/);
});

test("at the song's end the next one starts, with its sound, its credit and its lines", async ({ page }) => {
  test.slow();
  await watchAudio(page);
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/");
  await heroPlay(page).click();
  await expect.poll(() => underWay(page)).toBe(true);
  const [first, second] = songs;
  // Four seconds before the end: the sound runs out, and the next song takes over.
  await seekTo(page, first.durationMs - 4000);
  await expect.poll(() => playingSrc(page), { timeout: 15_000 }).toBe(second.clip!.opus);
  await expect(heroCredit(page)).toContainText(`“${second.title}” by ${second.artist}`);
  await expect.poll(() => underWay(page), { timeout: 10_000 }).toBe(true);
  // The clock started the new song with its sound, from the top.
  expect((await clipAndLine(page)).clipMs).toBeLessThan(6000);
  // Its first line comes, in step with the sound.
  await expect.poll(async () => (await clipAndLine(page)).clipMs, { timeout: 15_000 }).toBeGreaterThan(second.lyrics[0].atMs + 300);
  await lineFollowsClip(page);
});

test("a hidden tab stops the sound with the clock, and the song stays playing to go on when it shows", async ({ page }) => {
  await watchAudio(page);
  await page.goto("/");
  await heroPlay(page).click();
  await expect.poll(() => sounding(page)).toBe(true);
  const setHidden = (hidden: boolean) =>
    page.evaluate((h) => {
      Object.defineProperty(document, "visibilityState", { value: h ? "hidden" : "visible", configurable: true });
      Object.defineProperty(document, "hidden", { value: h, configurable: true });
      document.dispatchEvent(new Event("visibilitychange"));
    }, hidden);
  await setHidden(true);
  await expect.poll(() => sounding(page)).toBe(false);
  await expect(page.locator("[data-window] [data-replica]")).toHaveAttribute("data-playing", "true");
  await setHidden(false);
  await expect.poll(() => sounding(page)).toBe(true);
});

test("scrolling on down the page keeps the song playing, as the app plays on in the tray", async ({ page }) => {
  await watchAudio(page);
  await page.goto("/");
  await heroPlay(page).click();
  await expect.poll(() => sounding(page)).toBe(true);
  await page.locator("#download").scrollIntoViewIfNeeded();
  await page.waitForTimeout(400);
  expect(await sounding(page)).toBe(true);
  await expect(page.locator("[data-window] [data-replica]")).toHaveAttribute("data-playing", "true");
});

test("while it plays, the clip is seeked only when the position jumps, not on the clock's ticks", async ({ page }) => {
  await watchAudio(page);
  await page.goto("/");
  await heroPlay(page).click();
  await expect.poll(() => underWay(page)).toBe(true);
  await page.evaluate(() => {
    const w = window as unknown as { __audio: HTMLMediaElement[]; __seeks: number };
    w.__seeks = 0;
    w.__audio[0].addEventListener("seeking", () => w.__seeks++);
  });
  await page.waitForTimeout(1500);
  expect(await page.evaluate(() => (window as unknown as { __seeks: number }).__seeks)).toBe(0);
  // A click on a line is a jump: one seek.
  await page.locator("[data-window] [data-lyrics] .line").nth(5).evaluate((b: HTMLElement) => b.click());
  await expect.poll(() => page.evaluate(() => (window as unknown as { __seeks: number }).__seeks)).toBe(1);
});

test("when the browser refuses to start the sound, the demo goes on muted and doesn't retry each frame", async ({ page }) => {
  await page.addInitScript(() => {
    const w = window as unknown as { __plays: number };
    w.__plays = 0;
    HTMLMediaElement.prototype.play = function () {
      w.__plays++;
      return Promise.reject(new DOMException("blocked", "NotAllowedError"));
    };
  });
  await page.goto("/");
  await heroPlay(page).click();
  const sound = page.locator("[data-stage] [data-sound]");
  await expect(sound).toHaveAttribute("aria-pressed", "false");
  await expect(page.locator("[data-window] [data-replica]")).toHaveAttribute("data-playing", "true");
  await page.waitForTimeout(800);
  expect(await page.evaluate(() => (window as unknown as { __plays: number }).__plays)).toBe(1);
});

test("the credits page credits all six tracks with their licence links, and says how the files were made", async ({ page }) => {
  await page.goto("/credits");
  const credits = page.locator("[data-music-credits]");
  for (const s of songs) {
    await expect(credits.locator(`#${s.id}`), s.title).toContainText(`“${s.title}”`);
    const licence = s.credit[1][0] as { href: string };
    await expect(credits.locator(`a[href="${licence.href}"]`).first()).toBeVisible();
  }
  // CC BY 3.0 is the one seabirds track's: once in its row, once in the artists' wording.
  await expect(credits.locator('a[href="https://creativecommons.org/licenses/by/3.0/"]')).toHaveCount(2);
  await expect(credits).toContainText("plays whole, as the artist released it, with its loudness levelled and transcoded");
});

test("the built site ships only the free set's web clips: no raw downloads, no unused lyrics", () => {
  const dist = new URL("../dist/", import.meta.url);
  expect(existsSync(dist)).toBe(true);
  const all = readdirSync(dist, { recursive: true }).map(String);
  expect(all.filter((f) => /raw|unused|novox|\.mp3$|\.flac$|\.wav$|\.lrc$/i.test(f))).toEqual([]);
  expect(readdirSync(new URL("music/", dist)).sort()).toEqual(songs.flatMap((s) => [`${s.id}.m4a`, `${s.id}.webm`]).sort());
});

// `pnpm sets` builds the film's set beside dist/; this reads that build when it's there.
test("the film's set builds silent: no clips, no Sound switch, nothing that plays", () => {
  expect(setClips("cpk")).toEqual([]);
  const out = new URL("../node_modules/.song-sets/cpk/", import.meta.url);
  test.skip(!existsSync(out), "run `pnpm sets` first");
  expect(existsSync(new URL("music/", out))).toBe(false);
  const index = readFileSync(new URL("index.html", out), "utf8");
  expect(index).not.toContain("data-sound");
  expect(index).toContain("Try the player");
  expect(index).not.toContain("try your own media keys");
  const scripts = readdirSync(new URL("_astro/", out)).filter((f) => f.endsWith(".js"));
  for (const f of scripts) expect(readFileSync(new URL(`_astro/${f}`, out), "utf8"), f).not.toContain("/music/");
});

test("every player carries the same line, sound then credit", async ({ page }) => {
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

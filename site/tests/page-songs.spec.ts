import { songs } from "../src/data/songs";
import { readSongs } from "../src/scripts/read-songs";
import { wake, withoutLyrics } from "./helpers";
import { expect, test } from "./test";

test("the browser reads every song, credit and timed line exactly as the set gives it", async ({ page }) => {
  await page.goto("/");
  expect(await page.evaluate(readSongs)).toStrictEqual(songs);
});

test("a song served without its lines plays with the cover instead", async ({ page }) => {
  const song = songs.slice(1).find((s) => s.lyrics.length)!;
  await withoutLyrics(page, song.id);
  await page.route("**/music/**", (r) => r.abort());
  await page.goto("/#app");
  await wake(page);
  await page.locator(`#fly-song [data-song="${song.id}"]`).evaluate((button: HTMLElement) => button.click());
  const replica = page.locator("#replica");
  await expect(replica).toHaveAttribute("data-song", song.id);
  await expect(replica).toHaveAttribute("data-has-lyrics", "false");
  await expect(replica.locator(".lyrics-pill")).toHaveAccessibleName("No lyrics");
  await expect(replica.locator("[data-lyrics]")).toBeHidden();
});

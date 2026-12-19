import { expect, test, type Page } from "@playwright/test";
import { wake } from "./helpers";

// The page for the keyboard and the ear: the ways past things, what is said aloud, the
// capsule's words over the moving page, the taskbar clock.
test.use({ viewport: { width: 1440, height: 900 } });

/** Tabs until `name` has the focus (at most 60 presses). */
async function tabTo(page: Page, name: string) {
  for (let i = 0; i < 60; i++) {
    await page.keyboard.press("Tab");
    if ((await page.evaluate(() => document.activeElement?.textContent?.trim())) === name) return;
  }
  throw new Error(`never reached ${name}`);
}

test("Skip to the page takes the keys past the bar to the page", async ({ page }) => {
  await page.goto("/");
  await page.keyboard.press("Tab");
  const skip = page.getByRole("link", { name: "Skip to the page" });
  await expect(skip).toBeFocused();
  await expect(skip).toBeInViewport();
  await page.keyboard.press("Enter");
  await expect(page.locator("main")).toBeFocused();
});

test("Skip past the app shows where it can be seen when it has the focus, not under the bar", async ({ page }) => {
  await page.goto("/");
  await wake(page);
  await tabTo(page, "Skip past the app");
  const hit = await page.evaluate(() => {
    const a = document.activeElement as HTMLElement;
    const r = a.getBoundingClientRect();
    return document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2) === a;
  });
  expect(hit).toBe(true);
});

test("what is said aloud: the song once as it plays, not the scrobble row's every change", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("[data-announce][role=status]")).toHaveCount(1);
  // The scrobble row changes on every play, every song and part-way through each: it is shown,
  // not said.
  await expect(page.locator("[data-piece=scrobble] [role=status], [data-piece=scrobble] [aria-live]")).toHaveCount(0);
});

// The capsule's section names over the page: measured on the real pixels in glass.spec.ts.

test("the taskbar clock shows the visitor's time and moves on with the minute", async ({ page }) => {
  await page.clock.install({ time: new Date(2026, 10, 15, 22, 9, 30) });
  await page.goto("/#app");
  const clock = page.locator("[data-site-bar] [data-clock-time]");
  const want = (h: number, m: number) => page.evaluate(([h, m]) => new Date(2026, 10, 15, h, m).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" }), [h, m]);
  await expect(clock).toHaveText(await want(22, 9));
  await page.clock.runFor(31_000);
  await expect(clock).toHaveText(await want(22, 10));
});

test("record keys browse silently, activate once and leave the slider alone", async ({ page }) => {
  await page.goto("/");
  const picks = page.locator(".pick");
  const sound = page.locator(".deck [data-sound]");
  await expect(page.locator("[data-keys]")).toBeVisible();
  await page.keyboard.press("ArrowRight");
  await expect(picks.first()).toBeFocused();
  await page.keyboard.press("ArrowLeft");
  await expect(picks.last()).toBeFocused();
  await expect(page.locator(".pick-name").last()).toBeVisible();
  await expect(picks.first()).toHaveAttribute("aria-current", "true");
  await page.keyboard.press("Enter");
  await expect(picks.last()).toHaveAttribute("aria-current", "true");
  await page.keyboard.press("2");
  await expect(picks.nth(1)).toHaveAttribute("aria-current", "true");
  await expect(picks.nth(1)).toBeFocused();
  await expect(page.locator(".pick-name").last()).toBeHidden();
  await page.keyboard.press("p");
  await expect(page.locator("html")).toHaveAttribute("data-playing", "false");
  const before = await sound.getAttribute("aria-pressed");
  await page.keyboard.press("m");
  await expect(sound).not.toHaveAttribute("aria-pressed", before!);
  await page.locator(".scrub input").focus();
  await page.keyboard.press("1");
  await page.keyboard.press("p");
  await expect(picks.nth(1)).toHaveAttribute("aria-current", "true");
  await expect(page.locator("html")).toHaveAttribute("data-playing", "false");
});

test("the keyboard guide returns focus and remembers when single keys are off", async ({ page }) => {
  await page.goto("/");
  const help = page.locator("#keys");
  const entry = page.locator("[data-keys]");
  await expect(entry).toBeVisible();
  await entry.focus();
  await page.keyboard.press("?");
  await expect(help).toBeVisible();
  await page.keyboard.press("p");
  await expect(page.locator("html")).not.toHaveAttribute("data-playing", "true");
  await help.getByRole("checkbox").uncheck();
  await page.keyboard.press("Escape");
  await expect(entry).toBeFocused();
  await page.reload();
  await expect(entry).toBeVisible();
  await page.keyboard.press("?");
  await page.keyboard.press("2");
  await expect(help).toBeHidden();
  await expect(page.locator(".pick").first()).toHaveAttribute("aria-current", "true");
  await entry.click();
  await help.getByRole("checkbox").check();
  await help.getByRole("button", { name: "Done" }).click();
  await page.keyboard.press("n");
  await expect(page).toHaveURL(/#light$/);
});

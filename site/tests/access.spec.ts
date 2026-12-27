import { expect, test } from "./test";
import { wake } from "./helpers";

test("the keyboard can see each seek control while the waveform changes hands", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/");
  await expect(page.locator("html")).toHaveAttribute("data-journey-live", "");
  for (const [t, selector] of [[0.889, ".inside"], [0.946, ".deck"]] as const) {
    await page.locator(".journey").evaluate((el, t) => {
      scrollTo(0, el.offsetTop + t * (el.offsetHeight - innerHeight));
    }, t);
    const wave = page.locator(`.journey ${selector} .wave`);
    await expect.poll(() => wave.evaluate((el) => !!el.closest("[inert]"))).toBe(false);
    await page.keyboard.press("Shift");
    await wave.locator("input").focus();
    await expect(wave.locator("input")).toBeFocused();
    await expect(wave).toHaveCSS("opacity", "1");
    await expect(wave).toHaveCSS("outline-style", "solid");
  }
});

test("Home's words to press have room and each panel names its tab", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/#app");
  await wake(page);
  const app = page.locator("[data-window] [data-replica]");
  await app.locator(".lyrics-pill").press("Enter");
  for (const name of ["Related", "Lyrics", "Up next"]) {
    await app.getByRole("tab", { name }).press("Enter");
    await expect(app.getByRole("tabpanel", { name })).toBeVisible();
  }
  await app.locator('.bar [data-act="queue"]').press("Enter");
  await app.locator(".back").press("Enter");
  for (const words of [".band-from", "[data-band-all]"]) {
    await expect(app.locator(words)).toBeVisible();
    // (In the app's own pixels: the window is drawn a little smaller to fit the page.)
    expect(await app.locator(words).evaluate((el: HTMLElement) => el.offsetHeight), words).toBeGreaterThanOrEqual(24);
  }
});

test.describe("without script", () => {
  test.use({ javaScriptEnabled: false, reducedMotion: "reduce" });

  test("anchor links respect reduced motion on both pages", async ({ page }) => {
    for (const path of ["/", "/404"]) {
      await page.goto(path);
      await expect(page.locator("html")).toHaveCSS("scroll-behavior", "auto");
    }
  });
});

for (const colorScheme of ["dark", "light"] as const) {
  test(`the demo's tracks, selection and lines survive forced colours (${colorScheme})`, async ({ page }) => {
    await page.emulateMedia({ colorScheme, forcedColors: "active", reducedMotion: "reduce" });
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.goto("/#app");
    await wake(page);
    const app = page.locator("[data-window] [data-replica]");
    for (const selector of [".rail", ".vol-rail"]) {
      const track = app.locator(selector);
      await expect(track).toBeVisible();
      const color = await track.evaluate((el) => getComputedStyle(el).backgroundColor);
      const edge = await track.evaluate((el) => getComputedStyle(el).outlineColor);
      await expect(track).toHaveCSS("outline-style", "solid");
      await expect(track.locator("span")).toHaveCSS("background-color", edge);
      await expect(track.locator("span")).not.toHaveCSS("background-color", color);
    }
    await expect(app.getByRole("tab", { selected: true })).toHaveCSS("border-top-style", "solid");
    await expect(app.locator('[data-lines] .line[data-d="3"]').first()).toHaveCSS("filter", "none");
    await expect(app.locator('[data-lines] [aria-current]')).toHaveCSS("text-decoration-line", "underline");
  });
}

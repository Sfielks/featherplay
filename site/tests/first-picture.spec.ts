import { expect, test } from "./test";
import { ready, withoutScene } from "./helpers";
import manifest from "../src/scene/manifest.json" with { type: "json" };

// The weight budget counts every picture the page names (scripts/budget.mjs). What a visitor really
// fetches of the opening's: the one for their theme and screen, and the plain page's small ones only
// without script, in every engine.
const named = (theme: "dark" | "light") =>
  Object.entries(manifest.markup[theme]).map(([name, { file }]) => [file, name] as const);
const names = new Map([...named("dark"), ...named("light")]);

const screens = {
  desktop: { viewport: { width: 1280, height: 720 }, first: "poster" },
  upright: { viewport: { width: 820, height: 1180 }, first: "phone" },
  phone: { viewport: { width: 390, height: 844 }, first: "hand" },
} as const;

for (const theme of ["dark", "light"] as const) {
  for (const [screen, { viewport, first }] of Object.entries(screens)) {
    test(`a ${theme} ${screen} fetches one opening picture, its own`, async ({ browser, baseURL }) => {
      const page = await browser.newPage({ baseURL, viewport, colorScheme: theme });
      const asked: string[] = [];
      page.on("request", (r) => asked.push(new URL(r.url()).pathname.split("/").pop()!));
      await withoutScene(page);
      await page.goto("/");
      await ready(page);
      expect(asked.filter((f) => names.has(f))).toEqual([manifest.markup[theme][first].file]);
      await page.close();
    });
  }

  test(`a ${theme} phone whose own style sheet comes late still fetches one opening picture`, async ({ browser, baseURL }) => {
    const page = await browser.newPage({ baseURL, viewport: screens.phone.viewport, colorScheme: theme });
    const asked: string[] = [];
    page.on("request", (r) => asked.push(new URL(r.url()).pathname.split("/").pop()!));
    await withoutScene(page);
    await page.route(/\/_astro\/phone\.[^/]+\.css$/, async (route) => {
      await new Promise((done) => setTimeout(done, 1500));
      await route.continue();
    });
    await page.goto("/");
    await ready(page);
    await expect(page.locator("html")).toHaveAttribute("data-journey-live", "");
    expect(asked.filter((f) => names.has(f))).toEqual([manifest.markup[theme].hand.file]);
    await page.close();
  });

  test(`without script a ${theme} desktop fetches its opening and its three small pictures`, async ({ browser, baseURL }) => {
    const page = await browser.newPage({ baseURL, viewport: screens.desktop.viewport, colorScheme: theme, javaScriptEnabled: false });
    const asked = new Set<string>();
    page.on("request", (r) => asked.add(new URL(r.url()).pathname.split("/").pop()!));
    await page.goto("/");
    for (const name of [/mark beside the volume control/, /ridges around a white play triangle/, /in among the icon/])
      await page.locator("[data-opening]").getByRole("img", { name }).scrollIntoViewIfNeeded();
    const { poster, ...rest } = manifest.markup[theme];
    const small = Object.entries(rest).filter(([name]) => name.startsWith("small-")).map(([, { file }]) => file);
    await expect.poll(() => [...asked].filter((f) => names.has(f)).sort()).toEqual([poster.file, ...small].sort());
    await page.close();
  });
}

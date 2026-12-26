import { expect, test, type Page } from "@playwright/test";
import { fileURLToPath } from "node:url";
import { measure, measureVisitors } from "../scripts/budget.mjs";

// What a visitor really downloads, held against the lists the weight budget counts from
// (scripts/budget.mjs): a script asked for that isn't on its visitor's list would go uncounted, and
// one on the list that never comes is counted for nothing. The scene has a budget of its own.
const dist = fileURLToPath(new URL("../dist/", import.meta.url));
const lists = Object.fromEntries(measureVisitors(dist, measure(dist, "index.html")).map((v: { visitor: string; scripts: string[] }) => [v.visitor, v.scripts]));
const scene = /^_astro\/scene\.[\w-]+\.js$/;

/** Everything the page asks for from now on, by its path in the build. */
function asked(page: Page) {
  const paths = new Set<string>();
  page.on("request", (r) => paths.add(new URL(r.url()).pathname.slice(1)));
  return {
    all: () => [...paths],
    scripts: () => [...paths].filter((p) => p.endsWith(".js") && !scene.test(p)).sort(),
  };
}
/** A screen at a time to the end of the page, as a reader goes. */
async function read(page: Page) {
  await expect(page.locator("html")).toHaveAttribute("data-journey-live", "");
  for (;;) {
    const there = await page.evaluate(() => {
      scrollBy({ top: innerHeight * 0.8, behavior: "instant" });
      return scrollY + innerHeight >= document.documentElement.scrollHeight - 2;
    });
    await page.waitForTimeout(60);
    if (there) return;
  }
}

for (const [visitor, use] of Object.entries({
  desktop: { viewport: { width: 1600, height: 900 } },
  phone: { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true },
}))
  test.describe(`on a ${visitor}`, () => {
    test.use(use);
    test("the scripts asked for down to the page's end are the ones the budget counts, and no song is", async ({ page }) => {
      const seen = asked(page);
      await page.goto("/");
      await read(page);
      await expect.poll(seen.scripts).toEqual(lists[visitor]);
      expect(seen.all().filter((p) => p.startsWith("music/"))).toEqual([]);
      // What only the page's own controls bring is on the list too.
      if (visitor === "phone") {
        await page.locator("#light [data-all-rows]").click();
        await expect(page.getByRole("dialog", { name: "All measurements" })).toBeVisible();
      } else await page.locator("#light [data-all-rows]").click();
      expect(seen.scripts()).toEqual(lists[visitor]);
    });
  });

test("each visitor's list leaves out the other's script, and nothing else", () => {
  const own = (list: string[], other: string[]) => list.filter((f) => !other.includes(f)).map((f) => f.replace(/\.[\w-]+\.js$/, ""));
  expect(own(lists.desktop, lists.phone)).toEqual(["_astro/desk"]);
  expect(own(lists.phone, lists.desktop)).toEqual(["_astro/phone"]);
});

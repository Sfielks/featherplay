import { expect, test, type Page } from "./test";
import { laidOut } from "./helpers";

// Getting somewhere on the page: a link in the bar from the top, a link from outside to a
// #section, a reload part-way down. Just after a fresh load the sections below the first screen
// wait to be laid out, with an estimate of their height (content-visibility, release.ts); a
// glide's end is fixed as it starts, so a wrong estimate used to leave a link about 2,000 px
// short. Each is checked where it really lands, with no second scroll to help it.
test.use({ viewport: { width: 1440, height: 900 } });

/** Waits until the page has stopped moving (the same scrollY for 300 ms). */
async function still(page: Page) {
  // (A glide may take a moment to start: WebKit's does.)
  await page.waitForTimeout(250);
  let last = -1;
  let same = 0;
  await expect
    .poll(
      async () => {
        const y = await page.evaluate(() => scrollY);
        same = y === last ? same + 1 : 0;
        last = y;
        return same;
      },
      { intervals: [100], timeout: 8000 },
    )
    .toBeGreaterThanOrEqual(3);
}

/** How far the target's top is from where the page puts a target (its scroll padding), or 0
 *  when the page is at its end and can't bring the target any higher. */
const offBy = (page: Page, id: string) =>
  page.evaluate((id) => {
    const root = document.documentElement;
    const t = document.getElementById(id)!;
    const want = parseFloat(getComputedStyle(root).scrollPaddingTop) + parseFloat(getComputedStyle(t).scrollMarginTop);
    const top = t.getBoundingClientRect().top;
    const atEnd = scrollY >= root.scrollHeight - innerHeight - 1;
    return atEnd && top > want ? 0 : Math.round(top - want);
  }, id);

/** The page comes to its target, and stays there. (On a busy machine a glide can stand still for
 *  longer than still() waits, just short of its end.) */
async function lands(page: Page, id: string) {
  await expect.poll(async () => Math.abs(await offBy(page, id)), { timeout: 15_000 }).toBeLessThanOrEqual(3);
  await still(page);
  expect(Math.abs(await offBy(page, id))).toBeLessThanOrEqual(3);
}

for (const [name, id] of [
  ["Numbers", "light"],
  ["Lyrics", "lyrics"],
  ["Features", "kept"],
  ["Questions", "questions"],
] as const) {
  test(`the bar's ${name} link, clicked at the top, lands on its section`, async ({ page }) => {
    await page.goto("/");
    await page.locator("[data-site-bar]").getByRole("link", { name, exact: true }).click();
    await lands(page, id);
  });
}

test("Download's \"All the ways to get it\", from the top, lands on its section", async ({ page }) => {
  await page.goto("/");
  // Download opens its files; the flyout's last link goes to the section.
  await page.locator("[data-site-bar]").getByRole("link", { name: "Download", exact: true }).click();
  await page.locator("#fly-dl").getByRole("link", { name: "All the ways to get it" }).click();
  await lands(page, "download");
});

test("landing on a section past the story doesn't open the story's last beat (the song's flyout, still playing)", async ({ page }) => {
  for (const id of ["kept", "questions"]) {
    await page.goto(`/#${id}`);
    await still(page);
    await expect(page.locator("#fly-song"), id).toBeHidden();
  }
});

test("a link to a #section from outside lands on it", async ({ page }) => {
  await page.goto("/#questions");
  await lands(page, "questions");
  await expect(page.locator("[data-site-bar]")).toHaveAttribute("data-state", "capsule");
});

test("a reload part-way down comes back where it was, as the capsule", async ({ page }) => {
  await page.goto("/");
  await page.evaluate(() => document.getElementById("questions")!.scrollIntoView());
  await still(page);
  // (What is on the screen, not how far down that is: left before every section was laid out, the page above had
  // another height.)
  const at = () => page.evaluate(() => document.getElementById("questions")!.getBoundingClientRect().top);
  const y = await at();
  await page.reload();
  await still(page);
  expect(Math.abs((await at()) - y)).toBeLessThanOrEqual(4);
  await expect(page.locator("[data-site-bar]")).toHaveAttribute("data-state", "capsule");
});

test("the section on screen is the one the bar marks", async ({ page }) => {
  await page.goto("/");
  const bar = page.locator("[data-site-bar]");
  await bar.getByRole("link", { name: "Lyrics", exact: true }).click();
  await still(page);
  // (The row's; the sections flyout marks the same one.)
  await expect(bar.locator('.b-nav [data-sec][aria-current="true"]')).toHaveCount(1);
  await expect(bar.getByRole("link", { name: "Lyrics", exact: true })).toHaveAttribute("aria-current", "true");
  // Make it yours has no entry of its own: Features, the section after it, is lit there too.
  await page.evaluate(() => document.getElementById("yours")!.scrollIntoView({ block: "center" }));
  await still(page);
  await expect(bar.getByRole("link", { name: "Features", exact: true })).toHaveAttribute("aria-current", "true");
  await expect(bar.locator('.b-nav [data-sec][aria-current="true"]')).toHaveCount(1);
});

test("as the page starts, nothing eases in from the browser's own colours", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await page.goto("/");
  await page.evaluate(() => localStorage.setItem("fp-theme", "dark"));
  // The first frame of a reload: the guard is on, and no colour is on its way anywhere.
  await page.addInitScript(() => {
    addEventListener("DOMContentLoaded", () => {
      (window as unknown as { __boot: unknown }).__boot = {
        guard: document.documentElement.classList.contains("booting"),
        easing: document.getAnimations().filter((a) => a instanceof CSSTransition).length,
      };
    });
  });
  await page.reload();
  expect(await page.evaluate(() => (window as unknown as { __boot: unknown }).__boot)).toEqual({ guard: true, easing: 0 });
  await expect(page.locator("html")).not.toHaveClass(/booting/);
});

test("soon after a fresh load no section is left waiting to be laid out", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("html")).toHaveClass(/\bsplit\b/);
  await laidOut(page, 10_000);
});

// Wherever a section lands from a link, its title sits wholly below the floating capsule.
for (const [w, h] of [[390, 844], [1440, 900], [2560, 1270]] as const) {
  test(`landing on each section from a link leaves its title clear of the capsule (${w}x${h})`, async ({ page }) => {
    await page.setViewportSize({ width: w, height: h });
    await page.goto("/");
    await laidOut(page);
    const ids = await page.evaluate(() => [...document.querySelectorAll("main > section[id]:not([data-stage]) h2")].filter((t) => t.checkVisibility()).map((t) => t.closest("section")!.id));
    expect(ids.length).toBeGreaterThan(4);
    // And the questions' groups, which the index links to.
    for (const id of [...ids, "q-about", "q-account", "q-use"]) {
      await page.evaluate((id) => (location.hash = id), id);
      await still(page);
      const [title, cap] = await page.evaluate((id) => {
        // (The first that shows: on a phone a desktop's words are left out, and a group's name is in
        // the row above it.)
        const t = [...document.querySelectorAll(`#${id} :is(h2, h3, summary)`)].find((e) => e.checkVisibility())!.getBoundingClientRect();
        const c = document.querySelector("[data-site-bar] .cap-bg")!.getBoundingClientRect();
        return [{ top: t.top, bottom: t.bottom }, { bottom: c.height ? c.bottom : 0 }];
      }, id);
      expect(title.top, `${id} title under the capsule`).toBeGreaterThanOrEqual(cap.bottom + 8);
      expect(title.bottom, `${id} title on screen`).toBeLessThanOrEqual(h);
    }
  });
}

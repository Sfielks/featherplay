import { expect, test, type Page } from "@playwright/test";
import { release } from "../src/data/release";
import { laidOut } from "./helpers";
import { opening } from "./set";

// The questions, the download and the footer (Questions.astro, DownloadSection.astro,
// SiteFooter.astro). Static copy and download links are checked in content.spec.ts.
test.use({ viewport: { width: 1440, height: 900 } });

const faq = (page: Page) => page.locator("#questions");
const summary = (page: Page, q: string | RegExp) => faq(page).locator("summary", { hasText: q });

test("the questions people ask, in three groups, before the download", async ({ page }) => {
  await page.goto("/");
  await expect(faq(page).locator(".faq-group h3")).toHaveText(["About featherplay", "Your account", "Using it"]);
  for (const q of [
    "Is featherplay official?",
    "Do I need an account?",
    "How does signing in work?",
    "Is my account safe with it?",
    "What does it sound like?",
    "Does it work with stream overlays and Stream Deck?",
    "How does Listen together work?",
    "Can it play on TVs or network speakers?",
    "Does it run on Linux or macOS?",
    "Is it free?",
    "Some songs won’t play. Why?",
    "How do I report a bug?",
  ]) {
    await expect(summary(page, q)).toBeVisible();
  }
  const order = await page.evaluate(() => document.querySelector("#questions")!.compareDocumentPosition(document.querySelector("#download")!) & Node.DOCUMENT_POSITION_FOLLOWING);
  expect(order).toBeTruthy();
});

test("they start closed, and one answer is open at a time; the open one's question closes it", async ({ page }) => {
  await page.goto("/");
  await expect(faq(page).locator("details[open]")).toHaveCount(0);
  await summary(page, /download anything else/i).click();
  await expect(faq(page).locator("details[open] .answer")).toContainText("yt-dlp");
  await summary(page, "Is it free?").click();
  await expect(faq(page).locator("details[open]:not([data-closing])")).toHaveCount(1);
  await expect(faq(page).locator("details[open]")).toHaveCount(1);
  await expect(faq(page).locator("details[open] summary")).toContainText("Is it free?");
  await summary(page, "Is it free?").click();
  await expect(faq(page).locator("details[open]")).toHaveCount(0);
  await expect(page.locator("#download")).not.toContainText("yt-dlp");
});

/** Clicks a question and reports, by the time the answer has finished opening or closing, how
 *  far the page scrolled and the highest the question got on screen (read every frame). */
async function clickAndWatch(page: Page, q: string) {
  const s = summary(page, q);
  // Brought on screen first, and left a moment for the sections around it to render.
  await s.scrollIntoViewIfNeeded();
  await page.waitForTimeout(300);
  await s.scrollIntoViewIfNeeded();
  const before = await page.evaluate(() => scrollY);
  await s.click();
  return page.evaluate(
    ([q, before]) =>
      new Promise<{ scrolled: number; top: number }>((r) => {
        const el = [...document.querySelectorAll<HTMLElement>("#questions summary")].find((x) => x.textContent!.includes(q as string))!;
        let scrolled = 0;
        let top = Infinity;
        let frames = 0;
        const tick = () => {
          scrolled = Math.max(scrolled, Math.abs(scrollY - (before as number)));
          top = Math.min(top, el.getBoundingClientRect().y);
          if (++frames < 30) requestAnimationFrame(tick);
          else r({ scrolled, top });
        };
        requestAnimationFrame(tick);
      }),
    [q, before] as const,
  );
}

const qs = ["Is featherplay official?", "How does signing in work?", "Some songs won’t play. Why?", "Is it free?", "How do I report a bug?"];

// Clicks each question in turn and checks the page stays put; split in two tests so each
// stays well inside WebKit's 30 s (30 animation frames a click is slow there).
async function clickThrough(page: Page, order: string[]) {
  for (const q of order) {
    const { scrolled, top } = await clickAndWatch(page, q);
    // The page stays put; only a question that would have risen out of sight (the long
    // sign-in answer closing above it) is held at the line under the bar instead.
    expect(scrolled <= 1 || top >= 83, `${q}: scrolled ${scrolled}, top ${top}`).toBe(true);
    expect(top, q).toBeGreaterThan(0);
    await page.waitForTimeout(150);
    expect(await faq(page).locator("details[open]").count(), q).toBeLessThanOrEqual(1);
  }
}

test("opening and closing an answer leaves the page where it is: down the list, the open one closing above, then skipping back", async ({ page }) => {
  await page.goto("/");
  await laidOut(page);
  // Down the list (the open one closes above), then back up it (it closes below).
  await clickThrough(page, [...qs, qs[1], qs[3]]);
});

test("opening and closing an answer leaves the page where it is: skipping about, its own question closing it, near the end of the page too", async ({ page }) => {
  await page.goto("/");
  await laidOut(page);
  // Skipping about (above and below), and the open one's own question (none left open).
  await clickThrough(page, [qs[0], qs[4], qs[2], qs[2], qs[4], qs[0]]);
  // At the very end of the page, the last question closed: the page isn't pulled up.
  await page.evaluate(() => scrollTo(0, document.documentElement.scrollHeight));
  const last = summary(page, "How do I report a bug?");
  if ((await last.locator("xpath=..").getAttribute("open")) === null) await last.click();
  await page.waitForTimeout(400);
  await last.scrollIntoViewIfNeeded();
  expect((await clickAndWatch(page, "How do I report a bug?")).scrolled).toBeLessThanOrEqual(1);
});

test("a question that would rise out of sight when a long answer closes above it is held under the bar", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 600 });
  await page.goto("/");
  await laidOut(page);
  const open = summary(page, "How does signing in work?");
  await open.click();
  await page.waitForTimeout(400);
  // The next question, brought just under the bar: the long answer above it closes.
  const next = open.locator("xpath=../following-sibling::details[1]/summary");
  await next.evaluate((el) => scrollBy(0, el.getBoundingClientRect().top - 100));
  await page.waitForTimeout(200);
  await next.click();
  await page.waitForTimeout(500);
  const y = (await next.boundingBox())!.y;
  expect(y).toBeGreaterThanOrEqual(80);
  expect(y).toBeLessThanOrEqual(101);
});

test("the keyboard opens and closes an answer; with reduced motion the swap is at once", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  await summary(page, "Is featherplay official?").focus();
  await page.keyboard.press("Enter");
  await expect(faq(page).locator("details[open] summary")).toContainText("Is featherplay official?");
  expect(await faq(page).locator("details[open] [data-answer]").evaluate((a) => a.getAnimations().length)).toBe(0);
  // The next one down, by the keyboard: the one above shuts at once.
  await summary(page, "Is it free?").focus();
  await page.keyboard.press("Enter");
  await expect(faq(page).locator("details[open]")).toHaveCount(1);
  await expect(faq(page).locator("details[open] summary")).toContainText("Is it free?");
  await page.keyboard.press("Enter");
  await expect(faq(page).locator("details[open]")).toHaveCount(0);
});

test.describe("without JavaScript", () => {
  test.use({ javaScriptEnabled: false });
  test("the questions are plain details that open and close, one at a time (the browser's own)", async ({ page }) => {
    await page.goto("/");
    await summary(page, "Is it free?").click();
    await expect(faq(page).locator("details[open] .answer")).toBeVisible();
    await summary(page, "Do I need an account?").click();
    await expect(faq(page).locator("details[open]")).toHaveCount(1);
    await summary(page, "Do I need an account?").click();
    await expect(faq(page).locator("details[open]")).toHaveCount(0);
  });
});

test("the footer's unofficial notice opens the answer to \"Is featherplay official?\"", async ({ page }) => {
  await page.goto("/");
  await laidOut(page);
  await page.locator("footer").getByRole("link", { name: "Unofficial notice" }).click();
  await expect(page).toHaveURL(/#official$/);
  await expect(page.locator("#official")).toHaveAttribute("open", "");
  // (A long glide up from the footer: with every engine at work at once it takes its time.)
  await expect(page.locator("#official")).toBeInViewport({ timeout: 15_000 });
  // It lands clear of the bar, not under it.
  await expect.poll(async () => Math.round((await page.locator("#official").boundingBox())!.y), { timeout: 10_000 }).toBeGreaterThan(100);
  await expect.poll(async () => Math.round((await page.locator("#official").boundingBox())!.y)).toBeLessThan(240);
});

test("the first-run notes sit in the card side by side, each with its mark", async ({ page }) => {
  await page.goto("/");
  const notes = page.locator("[data-download-card] [data-first-run] .fr");
  await expect(notes).toHaveCount(2);
  await expect(notes.nth(0)).toContainText("Run anyway");
  await expect(notes.nth(1)).toContainText("%APPDATA%\\featherplay");
  for (const n of await notes.all()) await expect(n.locator("svg")).toHaveCount(1);
  await notes.nth(0).scrollIntoViewIfNeeded();
  const [a, b] = [(await notes.nth(0).boundingBox())!, (await notes.nth(1).boundingBox())!];
  expect(Math.abs(a.y - b.y)).toBeLessThan(2);
});

test("the footer: its link columns, the unofficial line, the version and what it runs on; the music credits only as a link", async ({ page }) => {
  await page.goto("/");
  const footer = page.locator("footer");
  for (const [name, href] of [
    ["Download", "/#download"],
    ["Questions", "/#questions"],
    ["How we measured", "/method"],
    ["Music credits", "/credits"],
    ["GitHub", "https://github.com/candygoogy/featherplay"],
    ["Report a bug", "https://github.com/candygoogy/featherplay/issues"],
    ["MIT licence", "https://github.com/candygoogy/featherplay/blob/main/LICENSE"],
    ["Features", "/#kept"],
    ["How light?", "/#light"],
    ["Lyrics", "/#lyrics"],
    ["Releases and changes", "https://github.com/candygoogy/featherplay/releases"],
    ["Third-party licences", "https://github.com/candygoogy/featherplay/blob/main/THIRD_PARTY.md"],
    ["Unofficial notice", "/#official"],
    ["Make it yours", "/#yours"],
    ["What it connects to", "/#connects"],
    ["Uninstalling", "/#uninstall"],
    ["Coming from Pear", "https://github.com/candygoogy/featherplay#coming-from-pear"],
    ["Privacy", "/#privacy"],
    ["candygoogy", "https://github.com/candygoogy"],
    ["Back to top", "#top"],
  ]) {
    await expect(footer.getByRole("link", { name, exact: true })).toHaveAttribute("href", href);
  }
  await expect(footer).toContainText("Free and unofficial");
  await expect(footer.getByRole("link", { name: `Version ${release.version}` })).toHaveAttribute("href", release.url);
  await expect(footer).toContainText("Windows and Linux (experimental)");
  await footer.scrollIntoViewIfNeeded();
  await expect(footer.locator("[data-note='end']")).toHaveClass(/written/);
  await expect(page.locator("[data-note='end']")).toHaveCount(1);
  for (const id of ["download", "kept", "light", "lyrics", "yours", "questions", "official", "connects", "uninstall", "privacy", "from-pear"]) {
    await expect(page.locator(`#${id}`)).toHaveCount(1);
  }
  await expect(footer).not.toContainText("Josh Woodward");
  await expect(footer).not.toContainText("CC BY");
  await footer.getByRole("link", { name: "Music credits" }).click();
  await expect(page).toHaveURL(/\/credits$/);
  await expect(page.locator("[data-music-credits]")).toBeVisible();
});

test("the first screen's credit line links to the full credits, at the song playing", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("[data-stage] [data-credit] [data-credit-all]")).toHaveAttribute("href", `/credits#${opening.id}`);
  await page.goto(`/credits#${opening.id}`);
  await expect(page.locator(`[id="${opening.id}"]`)).toContainText(opening.title);
});

test("the questions' index stays in view beside them and marks the group being read", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/");
  await laidOut(page);
  const index = page.locator("[data-faq-index]");
  await page.locator("#q-use").evaluate((g) => g.scrollIntoView({ block: "start" }));
  await expect(index.locator('a[aria-current="true"]')).toHaveText("Using it");
  await expect(index).toBeInViewport();
  await page.locator("#q-account").evaluate((g) => g.scrollIntoView({ block: "start" }));
  await expect(index.locator('a[aria-current="true"]')).toHaveText("Your account");
});

test("the phone footer opens a link group from the keyboard and keeps desktop links available", async ({ page, browserName }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/#download");
  const foot = page.locator("footer");
  const nav = foot.getByRole("navigation");
  const product = nav.getByRole("button", { name: "Product" });
  await expect(nav.getByRole("button")).toHaveCount(4);
  await expect(nav.getByRole("link")).toHaveCount(0);
  await expect(foot.getByRole("link", { name: `Version ${release.version}` })).toBeVisible();
  await product.focus();
  await page.keyboard.press("Enter");
  await expect(product).toHaveAttribute("aria-expanded", "true");
  await expect(nav.getByRole("link", { name: "Features" })).toHaveAttribute("href", "/#kept");
  await expect(product).toBeFocused();
  // This WebKit port tabs between form controls, skipping even plain links.
  if (browserName !== "webkit") {
    await page.keyboard.press("Tab");
    await expect(nav.getByRole("link", { name: "Download" })).toBeFocused();
    await page.keyboard.press("Shift+Tab");
  }
  await page.keyboard.press("Space");
  await expect(product).toHaveAttribute("aria-expanded", "false");
  await expect(nav.getByRole("link")).toHaveCount(0);
  await page.setViewportSize({ width: 1440, height: 900 });
  await expect(nav.getByRole("button")).toHaveCount(0);
  await expect(nav.getByRole("link", { name: "Features" })).toBeVisible();
});

test("Make it yours leaves only the panel padding below the scaled player", async ({ page }) => {
  await page.setViewportSize({ width: 384, height: 672 });
  await page.goto("/#yours");
  const stage = page.locator("[data-yours-stage]");
  await expect(stage.locator("[data-yours-window]")).toBeVisible();
  for (const width of [384, 768, 320]) {
    await page.setViewportSize({ width, height: 800 });
    await expect.poll(() => stage.evaluate((el) => {
      const player = el.querySelector("[data-yours-window]")!.getBoundingClientRect();
      const gap = el.getBoundingClientRect().bottom - player.bottom;
      return Math.abs(gap - parseFloat(getComputedStyle(el).paddingBottom));
    })).toBeLessThan(1);
  }
});

test("the closing record fits beside the phone heading and follows the song on desktop", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/#download");
  const { gap, overlap } = await page.locator("[data-download-card]").evaluate((card) => {
    const record = card.querySelector(".dl-shot .sleeve")!.getBoundingClientRect();
    const heading = card.querySelector("#download-title")!.getBoundingClientRect();
    return { gap: record.left - heading.right, overlap: heading.bottom - record.top };
  });
  expect(gap).toBeGreaterThan(0);
  expect(overlap).toBeGreaterThan(0);
  // The download sleeve follows a song change on desktop.
  await page.setViewportSize({ width: 1440, height: 900 });
  await expect(page.locator(".dl-shot")).toBeVisible();
  await page.keyboard.press("2");
  await expect(page.locator(".dl-shot [data-bind=cover]").first()).toHaveAttribute("src", (await page.locator(".pick img").nth(1).getAttribute("src"))!);
});

test("a phone can copy the canonical download link without a share sheet", async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "share", { value: undefined });
    Object.defineProperty(navigator, "clipboard", { value: { writeText: async (url: string) => { document.body.dataset.copied = url; } } });
  });
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto("/#download");
  await page.getByRole("button", { name: "Copy download link" }).click();
  await expect(page.locator("body")).toHaveAttribute("data-copied", "https://featherplay.candygoogy.dev/#download");
  await expect(page.locator("[data-send]")).toHaveText("Link copied");
});

test("dismissing the share sheet leaves a phone ready to share again", async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "share", { value: async ({ url }: ShareData) => {
      document.body.dataset.shared = url;
      throw new DOMException("Dismissed", "AbortError");
    } });
  });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/#download");
  const send = page.getByRole("button", { name: "Send yourself the link" });
  await send.click();
  await expect(page.locator("body")).toHaveAttribute("data-shared", "https://featherplay.candygoogy.dev/#download");
  await expect(send).toBeVisible();
});

test("when the clipboard is blocked the link can still be selected on a small phone", async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "share", { value: undefined });
    Object.defineProperty(navigator, "clipboard", { value: undefined });
  });
  await page.setViewportSize({ width: 320, height: 640 });
  await page.goto("/#download");
  await page.getByRole("button", { name: "Copy download link" }).click();
  const link = page.getByRole("textbox", { name: "Download link" });
  await expect(link).toHaveValue("https://featherplay.candygoogy.dev/#download");
  await expect(link).toBeFocused();
  expect(await link.evaluate((el: HTMLInputElement) => el.selectionEnd === el.value.length && el.selectionStart === 0)).toBe(true);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(320);
});

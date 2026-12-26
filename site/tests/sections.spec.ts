import { expect, test, type Page } from "./test";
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

test("they start closed and open on their own: an open answer stays while others open, and its question closes it", async ({ page }) => {
  await page.goto("/");
  const open = faq(page).locator("details[open]");
  await expect(open).toHaveCount(0);
  await summary(page, /download anything else/i).click();
  await expect(open.locator(".answer")).toContainText("yt-dlp");
  await summary(page, "Is it free?").click();
  await expect(open).toHaveCount(2);
  await summary(page, /download anything else/i).click();
  await expect(open).toHaveCount(1);
  await expect(open.locator("summary")).toContainText("Is it free?");
  await expect(page.locator("#download")).not.toContainText("yt-dlp");
});

/** Presses a question and steps its answer through its way (held at each point, so that a slow
 *  engine's few frames can't miss it): how far the question and the page moved, and the answer's
 *  heights at 0, 10, 25, 50 and 100 %. */
async function press(page: Page, i: number) {
  return faq(page)
    .locator("details")
    .nth(i)
    .evaluate(async (d) => {
      const s = d.querySelector("summary")!;
      const body = d.querySelector<HTMLElement>("[data-answer]")!;
      const frame = () => new Promise((r) => requestAnimationFrame(r));
      const [top, y] = [s.getBoundingClientRect().top, scrollY];
      const out = { moved: 0, scrolled: 0, heights: [] as number[], left: 0 };
      const look = () => {
        out.moved = Math.max(out.moved, Math.abs(s.getBoundingClientRect().top - top));
        out.scrolled = Math.max(out.scrolled, Math.abs(scrollY - y));
      };
      s.click();
      const [way] = body.getAnimations();
      if (!way) return out;
      way.pause();
      const end = Number(way.effect!.getComputedTiming().endTime);
      for (const at of [0, 0.1, 0.25, 0.5, 1]) {
        way.currentTime = at === 1 ? end - 0.01 : at * end;
        await frame();
        look();
        out.heights.push(body.getBoundingClientRect().height);
      }
      way.finish();
      while (body.getAnimations({ subtree: true }).length) await frame();
      look();
      out.left = body.style.length;
      return out;
    });
}

test("every question opens and closes gradually, staying where it was pressed", async ({ page }) => {
  test.slow();
  await page.goto("/");
  await laidOut(page);
  const n = await faq(page).locator("summary").count();
  // Down the list, all left open, then a few of them closed again.
  for (const i of [...Array(n).keys(), 0, 7, n - 1]) {
    await faq(page).locator("summary").nth(i).evaluate((el) => el.scrollIntoView({ block: "center", behavior: "instant" }));
    await page.waitForTimeout(60);
    const seen = await press(page, i);
    expect(seen.moved, `question ${i} moved`).toBeLessThanOrEqual(1);
    expect(seen.scrolled, `question ${i} scrolled the page`).toBeLessThanOrEqual(1);
    // Neither at once nor in one leap: each point on the way lies further than the one before.
    const h = seen.heights;
    const way = h[4] > h[0] ? h : [...h].reverse();
    expect(h, `question ${i} eased`).toHaveLength(5);
    expect(Math.min(...way.slice(1).map((v, k) => v - way[k])), `question ${i} on its way: ${h}`).toBeGreaterThan(1);
    expect(seen.left, `question ${i} leaves nothing behind`).toBe(0);
  }
  await expect(faq(page).locator("details[open]")).toHaveCount(n - 3);
});

test("at the very end of the page the last question closes without the page being pulled up", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 1900 });
  await page.goto("/");
  await laidOut(page);
  const n = await faq(page).locator("summary").count();
  await press(page, n - 1);
  await page.evaluate(() => scrollTo({ top: document.documentElement.scrollHeight, behavior: "instant" }));
  await page.waitForTimeout(100);
  const seen = await press(page, n - 1);
  expect(seen.moved).toBeLessThanOrEqual(1);
  expect(seen.scrolled).toBeLessThanOrEqual(1);
});

test("several answers closed at the page's end leave no empty ground once the reader scrolls up", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 1900 });
  await page.goto("/");
  await laidOut(page);
  const n = await faq(page).locator("summary").count();
  const last = [n - 1, n - 2, n - 3];
  for (const i of [5, 7, ...last]) await press(page, i);
  await page.evaluate(() => scrollTo({ top: document.documentElement.scrollHeight, behavior: "instant" }));
  await page.waitForTimeout(100);
  const ground = () => page.locator("[data-faq]").evaluate((el) => el.getBoundingClientRect().bottom - el.lastElementChild!.getBoundingClientRect().bottom - parseFloat(getComputedStyle(el).paddingBottom) - parseFloat(getComputedStyle(el).borderBottomWidth));
  for (const i of last) expect((await press(page, i)).moved).toBeLessThanOrEqual(1);
  // As far as the reader scrolls up, so much of it goes, and the download below it stays put.
  const held = await ground();
  const y = (await page.locator("#download").boundingBox())!.y;
  expect(held).toBeGreaterThan(300);
  await page.evaluate(() => scrollBy({ top: -200, behavior: "instant" }));
  await expect.poll(ground).toBeCloseTo(held - 200, 0);
  expect(Math.abs((await page.locator("#download").boundingBox())!.y - y)).toBeLessThanOrEqual(1);
  await page.evaluate((d) => scrollBy({ top: -d, behavior: "instant" }), held);
  await expect.poll(ground).toBeCloseTo(0, 0);
  await expect(page.locator("[data-faq]")).not.toHaveAttribute("style", /min-height/);
});

test("pressed again on its way, an answer turns round from where it is; a link opens one that is closing", async ({ page }) => {
  await page.goto("/");
  await laidOut(page);
  const d = page.locator("#connects");
  await d.evaluate((el) => el.scrollIntoView({ block: "center", behavior: "instant" }));
  const turned = await d.evaluate(async (d) => {
    const s = d.querySelector("summary")!;
    const body = d.querySelector<HTMLElement>("[data-answer]")!;
    s.click();
    for (const a of body.getAnimations({ subtree: true })) {
      a.pause();
      a.currentTime = 120;
    }
    const before = body.getBoundingClientRect().height;
    s.click();
    return [before, body.getBoundingClientRect().height];
  });
  expect(turned[0]).toBeGreaterThan(20);
  expect(Math.abs(turned[1] - turned[0])).toBeLessThan(2);
  await expect(d).not.toHaveAttribute("open", /.*/);
  // Closing as a link asks for it: it stays open.
  await d.evaluate((d) => {
    const s = d.querySelector("summary")!;
    s.click();
    s.click();
    location.hash = "#connects";
  });
  await page.waitForTimeout(700);
  await expect(d).toHaveAttribute("open", "");
  await expect(d).not.toHaveAttribute("data-closing", /.*/);
});

test("on a phone one group shows at a time and an answer opens over the page, which stays where it is", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/");
  await laidOut(page);
  const rows = faq(page).locator("summary").filter({ visible: true });
  const index = faq(page).getByRole("navigation", { name: "Question groups" });
  await expect(rows.first()).toContainText("Is featherplay official?");
  const about = await rows.allInnerTexts();
  await index.getByRole("link", { name: "Account" }).click();
  await expect(index.locator("[aria-current]")).toHaveText("Account", { useInnerText: true });
  await expect(summary(page, "How does signing in work?")).toBeVisible();
  for (const q of about) await expect(rows.filter({ hasText: q.trim() })).toHaveCount(0);
  const row = summary(page, "How does signing in work?");
  await row.scrollIntoViewIfNeeded();
  const before = [await page.evaluate(() => scrollY), await row.boundingBox()];
  await row.click();
  const sheet = page.getByRole("dialog", { name: "How does signing in work?" });
  await expect(sheet).toBeVisible();
  // The whole answer, as it's written on a desktop.
  const words = (t: string | null) => t!.replace(/\s+/g, " ").trim();
  expect(words(await sheet.locator(".detail-body").textContent())).toBe(words(await row.locator("xpath=..").locator(".answer").textContent()));
  await expect(faq(page).locator("details[open]")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(sheet).toBeHidden();
  await expect(row).toBeFocused();
  expect([await page.evaluate(() => scrollY), await row.boundingBox()]).toEqual(before);
});

test("the keyboard opens and closes an answer; with reduced motion the swap is at once", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  await summary(page, "Is featherplay official?").focus();
  await page.keyboard.press("Enter");
  await expect(faq(page).locator("details[open] summary")).toContainText("Is featherplay official?");
  expect(await faq(page).locator("details[open] [data-answer]").evaluate((a) => a.getAnimations().length)).toBe(0);
  await page.keyboard.press("Enter");
  await expect(faq(page).locator("details[open]")).toHaveCount(0);
});

test.describe("without JavaScript", () => {
  test.use({ javaScriptEnabled: false });
  test("the questions are plain details that open and close (the browser's own)", async ({ page }) => {
    await page.goto("/");
    await summary(page, "Is it free?").click();
    await expect(faq(page).locator("details[open] .answer")).toBeVisible();
    await summary(page, "Is it free?").click();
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

test("on a phone a link to an answer still opens in a new tab when asked to", async ({ page }) => {
  await page.setViewportSize({ width: 600, height: 900 });
  await page.goto("/");
  await expect(page.locator("details#official summary")).toHaveAttribute("aria-haspopup", "dialog");
  const left = await page.locator('footer a[href="/#official"]').evaluate((a) => {
    const click = new MouseEvent("click", { bubbles: true, cancelable: true, ctrlKey: true });
    // Read last, then kept from opening the tab.
    let ours = false;
    window.addEventListener("click", (e) => ((ours = e.defaultPrevented), e.preventDefault()), { once: true });
    a.dispatchEvent(click);
    return !ours;
  });
  expect(left).toBe(true);
});

test("a link can reopen an answer while it is closing", async ({ page }) => {
  await page.goto("/#%6Ffficial");
  const answer = page.locator("#official .answer");
  await expect(answer).toBeVisible();
  // Both actions in the same frame so this also exercises a slow browser.
  await page.evaluate(async () => {
    document.querySelector<HTMLElement>("#official summary")!.click();
    document.querySelector<HTMLAnchorElement>('footer a[href="/#official"]')!.click();
    await Promise.allSettled(document.querySelector("#official [data-answer]")!.getAnimations().map(a => a.finished));
  });
  await expect(page).toHaveURL(/#official$/);
  await expect(answer).toBeVisible();
});

test("the questions' index still marks the group being read after landing on a malformed fragment", async ({ page }) => {
  const errors: string[] = [];
  page.on("pageerror", e => errors.push(e.message));
  await page.goto("/#%");
  expect(errors).toEqual([]);
  await laidOut(page);
  const index = page.locator("[data-faq-index]");
  for (const [group, label] of [["#q-use", "Using it"], ["#q-account", "Your account"]]) {
    await page.locator(group).evaluate((g) => g.scrollIntoView({ block: "start" }));
    await expect(index.locator('a[aria-current="true"]')).toHaveText(label, { useInnerText: true });
    await expect(index).toBeInViewport();
  }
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
  // A phone passes the download on, in place of the link to it.
  await expect(nav.getByRole("link", { name: "Download" })).toHaveCount(0);
  const pass = nav.getByRole("button", { name: /^(Share|Copy) desktop link$/ });
  // This WebKit port tabs between form controls, skipping even plain links.
  if (browserName !== "webkit") {
    await page.keyboard.press("Tab");
    await expect(pass).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(nav.getByRole("link", { name: "Features" })).toBeFocused();
    await page.keyboard.press("Shift+Tab");
    await page.keyboard.press("Shift+Tab");
  }
  await page.keyboard.press("Space");
  await expect(product).toHaveAttribute("aria-expanded", "false");
  await expect(nav.getByRole("link")).toHaveCount(0);
  await page.setViewportSize({ width: 1440, height: 900 });
  await expect(nav.getByRole("button")).toHaveCount(0);
  await expect(nav.getByRole("link", { name: "Features" })).toBeVisible();
  await expect(nav.getByRole("link", { name: "Download" })).toBeVisible();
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

test("the closing record fits above the phone heading and follows the song on desktop", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/#download");
  const { gap, sides } = await page.locator("[data-download-card]").evaluate((card) => {
    const record = card.querySelector(".dl-shot .sleeve")!.getBoundingClientRect();
    const words = [...card.querySelectorAll("#download-title, .dl-phone > *")].map((e) => e.getBoundingClientRect()).filter((r) => r.height > 2);
    return {
      gap: Math.min(...words.map((w) => w.top)) - record.bottom,
      sides: [record.left, innerWidth - record.right],
    };
  });
  expect(gap).toBeGreaterThan(0);
  for (const side of sides) expect(side).toBeGreaterThan(0);
  // The download sleeve follows a song change on desktop.
  await page.setViewportSize({ width: 1440, height: 900 });
  await expect(page.locator(".dl-shot")).toBeVisible();
  const second = (await page.locator(".pick img").nth(1).getAttribute("src"))!;
  // (A desktop's keys come with its script, asked for once the page is as wide.)
  await expect(async () => {
    await page.keyboard.press("2");
    await expect(page.locator(".dl-shot [data-bind=cover]").first()).toHaveAttribute("src", second, { timeout: 500 });
  }).toPass({ timeout: 10_000 });
});

test("where featherplay keeps things is set as paths, each on one line of a desktop's note", async ({ page }) => {
  await page.goto("/#download");
  const paths = page.locator("[data-first-run] code");
  await expect(paths).toHaveCount(2);
  for (const path of await paths.all()) {
    await expect(path).not.toHaveCSS("background-color", "rgba(0, 0, 0, 0)");
    expect(await path.evaluate((e) => e.getClientRects().length)).toBe(1);
  }
});

test("a phone can copy the canonical download link without a share sheet", async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "share", { value: undefined });
    Object.defineProperty(navigator, "clipboard", { value: { writeText: async (url: string) => { document.body.dataset.copied = url; } } });
  });
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto("/#download");
  await page.locator("#download").getByRole("button", { name: "Copy desktop link" }).click();
  await expect(page.locator("body")).toHaveAttribute("data-copied", "https://featherplay.candygoogy.dev/#download");
  await expect(page.locator(".dl-phone [data-send]")).toHaveText("Link copied");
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
  const send = page.locator("#download").getByRole("button", { name: "Share desktop link" });
  await send.click();
  await expect(page.locator("body")).toHaveAttribute("data-shared", "https://featherplay.candygoogy.dev/#download");
  await expect(send).toBeVisible();
});

for (const [what, width, height] of [["a tablet", 1180, 820], ["a phone on its side", 844, 390]] as const)
  test(`${what} is offered the link for a computer before the files, once a press; a computer isn't`, async ({ page }) => {
    await page.addInitScript(() => {
      Object.defineProperty(navigator, "share", { value: async ({ url }: ShareData) => { document.body.dataset.shared = `${document.body.dataset.shared ?? ""} ${url}`; } });
    });
    await page.setViewportSize({ width, height });
    const card = page.locator("#download");
    const send = card.getByRole("button", { name: "Share desktop link" });
    await page.goto("/#download");
    await expect(card.getByRole("link", { name: "Download the installer" })).toBeVisible();
    await expect(send).toBeHidden();
    // (An iPad says it's a Mac, with a touch screen.)
    await page.addInitScript(() => {
      Object.defineProperty(navigator, "userAgent", { value: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15" });
      Object.defineProperty(navigator, "maxTouchPoints", { value: 5 });
    });
    await page.reload();
    await expect(send).toBeVisible();
    const said = " https://featherplay.candygoogy.dev/#download";
    await expect.poll(async () => { await send.click(); return page.locator("body").getAttribute("data-shared"); }).toBe(said);
    // Turned upright the phone's own script has it: still one a press.
    await page.setViewportSize({ width: 500, height: 900 });
    await expect(page.locator(".dl-phone .to-share")).toBeVisible();
    await page.waitForTimeout(1200);
    await send.click();
    await expect(page.locator("body")).toHaveAttribute("data-shared", said + said);
  });

test("when the clipboard is blocked the link can still be selected on a small phone", async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "share", { value: undefined });
    Object.defineProperty(navigator, "clipboard", { value: undefined });
  });
  await page.setViewportSize({ width: 320, height: 640 });
  await page.goto("/#download");
  const copy = page.locator("#download").getByRole("button", { name: "Copy desktop link" });
  await copy.click();
  const link = page.getByRole("dialog", { name: "Copy desktop link" }).getByRole("textbox", { name: "Desktop link" });
  await expect(link).toHaveValue("https://featherplay.candygoogy.dev/#download");
  await expect(link).toBeFocused();
  expect(await link.evaluate((el: HTMLInputElement) => el.selectionEnd === el.value.length && el.selectionStart === 0)).toBe(true);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(320);
  await page.keyboard.press("Enter");
  await expect(link).toBeHidden();
  await expect(copy).toBeFocused();
});

test.describe("with a finger", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

  test("a tap leaves no ring where the focus goes, and a key brings it back", async ({ page }) => {
    await page.goto("/");
    const ringed = () => page.evaluate(() => {
      const { outlineStyle, outlineWidth } = getComputedStyle(document.activeElement!);
      return outlineStyle !== "none" && outlineWidth !== "0px";
    });
    const player = page.locator("#player");
    // (The sheet's own script is here once its covers are.)
    await expect(player.locator(".reel [data-song]").first()).toBeAttached();
    await page.locator(".dock .expand").tap();
    await expect(player.locator("[data-close]")).toBeFocused();
    expect(await ringed()).toBe(false);
    await player.locator("[data-close]").tap();
    await expect(player).toBeHidden();
    await expect(page.locator(".dock .expand")).toBeFocused();
    expect(await ringed()).toBe(false);
    await page.keyboard.press("Enter");
    await expect(player.locator("[data-close]")).toBeFocused();
    expect(await ringed()).toBe(true);
  });

  test("the page stays where it is behind the header's list, and goes to what's picked there", async ({ page }) => {
    await page.goto("/");
    await page.evaluate(() => scrollTo(0, 500));
    await page.locator("[data-secs]").tap();
    const list = page.locator("#fly-secs");
    await expect(list).toBeVisible();
    await page.mouse.move(200, 600);
    await page.mouse.wheel(0, 300);
    await page.waitForTimeout(400);
    expect(await page.evaluate(() => Math.round(scrollY))).toBe(500);
    await list.getByRole("link", { name: "Lyrics" }).tap();
    await expect(list).toBeHidden();
    await expect(page.locator("#lyrics h2").first()).toBeInViewport();
  });
});

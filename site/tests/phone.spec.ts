import type { Page } from "@playwright/test";
import { songs, demoStart } from "../src/data/songs";
import { stops } from "../src/scene/path";
import { expect, test } from "./test";
import { headlineFont } from "./helpers";
import { journey, live, memoryHeading, root, settled, to } from "./stage";

// The opening on a phone (src/styles/phone.css, src/scripts/phone.ts): the player at the screen's
// foot and the sheet that rises from it, the row of covers, the link for the computer, and the page
// where the stage can't run. With touch, as a phone has it. The stage itself, its scene and its
// scrolling are in journey.spec.ts.
test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

const dock = (page: Page) => page.getByRole("region", { name: "Music player" });
const sheet = (page: Page) => page.locator("#player");
const strip = (page: Page) => journey(page).locator(".crate .reel");
const scrolled = (page: Page) => page.evaluate(() => Math.round(scrollY));
const open = async (page: Page) => {
  await dock(page).getByRole("button", { name: /^Open player/ }).tap();
  await expect(sheet(page)).toBeVisible();
  await expect.poll(() => sheet(page).evaluate((e) => e.getAnimations().length)).toBe(0);
};
/** Everything that names the song says the same one. (The dock too while the sheet hides it.) */
const on = async (page: Page, i: number) => {
  for (const at of [page.locator(".dock"), sheet(page), journey(page).locator(".crate")]) await expect(at.locator("[data-bind=title]").first()).toHaveText(songs[i].title);
  await expect(strip(page).locator('[aria-pressed="true"]')).toHaveAttribute("data-song", songs[i].id);
};
/** The cover in the middle of a row. */
const middle = (page: Page, row: string) =>
  page.locator(row).evaluate((e) => {
    const at = e.getBoundingClientRect().left + e.clientWidth / 2;
    return [...e.children].map((c) => ({ song: (c as HTMLElement).dataset.song, off: Math.abs(c.getBoundingClientRect().left + c.getBoundingClientRect().width / 2 - at) })).sort((a, b) => a.off - b.off)[0];
  });
/** A finger from one place to another. */
async function drag(page: Page, from: { x: number; y: number }, by: { x?: number; y?: number }, ms = 300, steps = 10, lift: "touchEnd" | "touchCancel" = "touchEnd") {
  const cdp = await page.context().newCDPSession(page);
  // (With no `ms`, each a frame after the last by its own clock, however long the machine takes.)
  let clock = Date.now() / 1000;
  const send = (type: "touchStart" | "touchMove" | "touchEnd" | "touchCancel", at?: { x: number; y: number }) =>
    cdp.send("Input.dispatchTouchEvent", { type, touchPoints: at ? [at] : [], ...(ms ? {} : { timestamp: (clock += 0.016) }) });
  await send("touchStart", from);
  for (let i = 1; i <= steps; i++) {
    await send("touchMove", { x: from.x + ((by.x ?? 0) * i) / steps, y: from.y + ((by.y ?? 0) * i) / steps });
    if (ms) await page.waitForTimeout(ms / steps);
  }
  // (Slowing down first, as a hand does. Lifted at full speed a made-up finger starts a fling that a
  // browser without a screen can leave standing until the next touch.)
  if (ms) await page.waitForTimeout(120);
  await send(lift);
  await cdp.detach();
}
const centre = async (page: Page, selector: string) => {
  const b = (await page.locator(selector).boundingBox())!;
  return { x: b.x + b.width / 2, y: b.y + b.height / 2 };
};

test.beforeEach(async ({ page }) => {
  await page.route("**/music/**", (r) => r.abort());
});

test("the player is at the screen's foot at every stop and over the app below, and asks for no sound until it's pressed", async ({ page }) => {
  const asked: string[] = [];
  page.on("request", (r) => asked.push(new URL(r.url()).pathname));
  await page.goto("/");
  await live(page);
  const place = await dock(page).boundingBox();
  for (const t of stops) {
    await to(page, t);
    expect(await dock(page).boundingBox(), `${t}`).toEqual(place);
  }
  await page.evaluate(() => document.querySelector("#app [data-window]")!.scrollIntoView({ block: "center" }));
  await page.waitForTimeout(300);
  for (const name of [/^Open player/, /^Play$/, /^Next song$/]) {
    const on = await dock(page).getByRole("button", { name }).evaluate((e) => {
      const b = e.getBoundingClientRect();
      return e.contains(document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2));
    });
    expect(on, `${name} has nothing over it`).toBe(true);
  }
  expect(asked.filter((p) => p.startsWith("/music/"))).toEqual([]);
  await dock(page).getByRole("button", { name: "Play", exact: true }).tap();
  await expect(root(page)).toHaveAttribute("data-playing", "true");
  await expect.poll(() => asked.some((p) => p.startsWith("/music/"))).toBe(true);
  await dock(page).getByRole("button", { name: "Pause" }).tap();
  await expect(root(page)).toHaveAttribute("data-playing", "false");
  // The next song, everywhere, and round to the first after the last.
  for (const i of [1, 2, 3, 4, 5, 0]) {
    await dock(page).getByRole("button", { name: "Next song" }).tap();
    await on(page, i);
    await expect.poll(async () => { const { song, off } = await middle(page, ".crate .reel"); return song === songs[i].id && off < 1.5; }).toBe(true);
    // Its neighbours are there on either side, round the ends too.
    expect(await strip(page).evaluate((e) => [...e.children].map((c) => c.getBoundingClientRect()).filter((b) => b.right > 0 && b.left < innerWidth).length)).toBe(3);
  }
});

test("the sheet opens from the player without touching the song, holds the focus, and gives it back however it's closed", async ({ page }) => {
  await page.goto("/");
  await live(page);
  await to(page, stops[2]);
  const y = await scrolled(page);
  const opener = dock(page).getByRole("button", { name: /^Open player/ });
  const ways: [string, () => Promise<void>][] = [
    ["its chevron", () => sheet(page).getByRole("button", { name: "Close player" }).tap()],
    ["Escape", () => page.keyboard.press("Escape")],
    ["a tap beside it", () => page.touchscreen.tap(195, 30)],
    ["a long pull", async () => drag(page, await centre(page, "#player-title"), { y: 260 }, 700)],
    ["a flick from the song's name", async () => drag(page, await centre(page, "#player .readout"), { y: 100 }, 0, 2)],
  ];
  for (const [way, close] of ways) {
    await open(page);
    await expect(page.getByRole("dialog", { name: "Now playing" })).toBeVisible();
    await expect(sheet(page).getByRole("button", { name: "Close player" })).toBeFocused();
    await expect(root(page)).not.toHaveAttribute("data-playing", "true");
    await close();
    await expect(sheet(page), way).toBeHidden();
    await expect(opener, way).toBeFocused();
    expect(await scrolled(page), way).toBe(y);
  }
  await on(page, 0);
});

test("a short pull, one that's cancelled and one on the covers leave the sheet open, and the page behind it doesn't scroll", async ({ page }) => {
  await page.goto("/");
  await live(page);
  await to(page, stops[2]);
  const y = await scrolled(page);
  await open(page);
  const top = async () => Math.round((await sheet(page).boundingBox())!.y);
  const rest = await top();
  await drag(page, await centre(page, "#player-title"), { y: 60 }, 500);
  await expect.poll(top).toBe(rest);
  await drag(page, await centre(page, "#player-title"), { y: 300 }, 300, 10, "touchCancel");
  await expect.poll(top).toBe(rest);
  await drag(page, await centre(page, "#player .reel"), { y: -200 }, 200);
  await drag(page, { x: 195, y: 40 }, { y: -30 }, 200);
  await expect(sheet(page)).toBeVisible();
  expect(await scrolled(page)).toBe(y);
});

test("Tab goes round inside the sheet, and what's on it can all be reached", async ({ page }) => {
  await page.goto("/");
  await live(page);
  await open(page);
  const names = new Set<string>();
  for (let i = 0; i < 40; i++) {
    await page.keyboard.press("Tab");
    const at = await page.evaluate(() => {
      const e = document.activeElement!;
      return { in: e === document.body || !!e.closest("#player"), name: e.getAttribute("aria-label") ?? "" };
    });
    expect(at.in, `Tab ${i + 1}`).toBe(true);
    names.add(at.name);
  }
  for (const name of ["Close player", "Song credits", "Seek in song", "Previous song", "Play", "Next song", ...songs.map((s) => `Play ${s.title} by ${s.artist}`)]) expect([...names]).toContain(name);
});

test("the sheet's controls drive the one player: a line, the clock, the transport, the credits", async ({ page }) => {
  await page.goto("/");
  await live(page);
  await open(page);
  const seek = sheet(page).getByRole("slider", { name: "Seek in song" });
  await expect(seek).toHaveValue(String(demoStart.positionMs));
  const next = sheet(page).locator(".couplet .next");
  const at = await next.getAttribute("data-at");
  await next.tap();
  await expect(root(page)).toHaveAttribute("data-playing", "true");
  expect(Number(await seek.inputValue())).toBeGreaterThanOrEqual(Number(at));
  await sheet(page).getByRole("button", { name: "Pause" }).tap();
  await expect(root(page)).toHaveAttribute("data-playing", "false");
  // (It is written once a second: what it says may be that much behind.)
  const before = Number(await seek.inputValue());
  await seek.focus();
  await page.keyboard.press("ArrowRight");
  await expect.poll(async () => Math.floor((Number(await seek.inputValue()) - before) / 1000)).toBe(5);
  await sheet(page).getByRole("button", { name: "Next song" }).tap();
  await on(page, 1);
  await sheet(page).getByRole("button", { name: "Previous song" }).tap();
  await sheet(page).getByRole("button", { name: "Previous song" }).tap();
  await on(page, 5);
  await sheet(page).getByRole("button", { name: "Song credits" }).tap();
  const credit = page.getByRole("dialog", { name: "Song credits" });
  await expect(credit).toBeVisible();
  await expect(credit.getByRole("link", { name: "CC BY 4.0" })).toHaveAttribute("href", /creativecommons/);
  // Escape puts away the one on top.
  await page.keyboard.press("Escape");
  await expect(credit).toBeHidden();
  await expect(sheet(page)).toBeVisible();
});

test("the song goes to where a finger is on its peaks, tapped or drawn along, at the ends too", async ({ page }) => {
  await page.goto("/");
  await live(page);
  await open(page);
  const seek = sheet(page).getByRole("slider", { name: "Seek in song" });
  const at = () => seek.evaluate((e: HTMLInputElement) => e.valueAsNumber / Number(e.max));
  const { x, y, width, height } = (await seek.boundingBox())!;
  for (const part of [0.04, 0.5, 0.96]) {
    await page.touchscreen.tap(x + width * part, y + height / 2);
    await expect.poll(async () => Math.abs((await at()) - part)).toBeLessThan(0.008);
  }
  await drag(page, { x: x + width * 0.2, y: y + height / 2 }, { x: width * 0.4 });
  await expect.poll(async () => Math.abs((await at()) - 0.6)).toBeLessThan(0.008);
  await expect(root(page)).toHaveAttribute("data-playing", "false");
});

test("what was tapped looks as it did before, without another touch elsewhere", async ({ page }) => {
  await page.goto("/");
  await live(page);
  const ground = (e: Element) => getComputedStyle(e).backgroundColor;
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("DOM.enable");
  await cdp.send("CSS.enable");
  /** A tap leaves the same ground, also while the finger was the last to be there: a phone goes on with
   *  :hover until the next touch. (It is held here, as the tests' browser may let go of it by itself once
   *  it has drawn again.) */
  const tapped = async (button: ReturnType<Page["locator"]>) => {
    const before = await button.evaluate(ground);
    await button.tap();
    await button.evaluate((e) => e.setAttribute("data-tapped", ""));
    const { root } = await cdp.send("DOM.getDocument", { depth: 0 });
    const { nodeId } = await cdp.send("DOM.querySelector", { nodeId: root.nodeId, selector: "[data-tapped]" });
    await cdp.send("CSS.forcePseudoState", { nodeId, forcedPseudoClasses: ["hover"] });
    await button.evaluate((e) => Promise.allSettled(e.getAnimations().map((a) => a.finished)));
    await expect.poll(() => button.evaluate(ground)).toBe(before);
    await cdp.send("CSS.forcePseudoState", { nodeId, forcedPseudoClasses: [] });
    await button.evaluate((e) => e.removeAttribute("data-tapped"));
  };
  await open(page);
  await tapped(sheet(page).getByRole("button", { name: "Next song" }));
  await tapped(sheet(page).locator(".transport .pp"));
  await page.keyboard.press("Escape");
  await expect(sheet(page)).toBeHidden();
  await tapped(page.locator("#lyrics").getByRole("button", { name: "Lines half a second later" }));
});

test("a swipe on the covers takes the next song, paused as it was, once it has come to rest", async ({ page }) => {
  await page.goto("/");
  await live(page);
  await to(page, 1);
  await page.evaluate(() => {
    const w = window as unknown as { titles: string[] };
    w.titles = [];
    const title = document.querySelector(".dock [data-bind=title]")!;
    new MutationObserver(() => w.titles.at(-1) !== title.textContent && w.titles.push(title.textContent!)).observe(title, { childList: true, characterData: true, subtree: true });
  });
  const y = await scrolled(page);
  const at = await centre(page, ".crate .reel");
  // Not far enough: it goes back, and nothing changes.
  await drag(page, at, { x: -50 }, 500);
  await page.waitForTimeout(600);
  await on(page, 0);
  await drag(page, at, { x: -190 }, 250);
  await on(page, 1);
  await expect.poll(async () => (await middle(page, ".crate .reel")).off).toBeLessThan(1.5);
  await expect(root(page)).not.toHaveAttribute("data-playing", "true");
  // Back, and over the first one's edge to the last.
  await drag(page, at, { x: 190 }, 250);
  await on(page, 0);
  await page.waitForTimeout(600);
  await drag(page, at, { x: 190 }, 250);
  await on(page, 5);
  await expect.poll(async () => (await middle(page, ".crate .reel")).off).toBeLessThan(1.5);
  expect(await middle(page, ".crate .reel")).toMatchObject({ song: songs[5].id });
  expect(await page.evaluate(() => (window as unknown as { titles: string[] }).titles)).toEqual([1, 0, 5].map((i) => songs[i].title));
  // The page itself stays where it is, and goes on playing where it plays.
  expect(await scrolled(page)).toBe(y);
  await dock(page).getByRole("button", { name: "Play", exact: true }).tap();
  await drag(page, at, { x: -190 }, 250);
  await on(page, 0);
  await expect(root(page)).toHaveAttribute("data-playing", "true");
});

test("a tap on a cover plays it, a tap on the one that plays doesn't start it over, and the arrow keys go along the row", async ({ page }) => {
  await page.goto("/");
  await live(page);
  await to(page, 1);
  const cover = (i: number) => strip(page).getByRole("button", { name: `Play ${songs[i].title} by ${songs[i].artist}` });
  // (Its neighbour shows at the screen's edge.)
  await page.touchscreen.tap(375, (await centre(page, ".crate .reel")).y);
  await on(page, 1);
  await expect(root(page)).toHaveAttribute("data-playing", "true");
  await dock(page).getByRole("button", { name: "Pause" }).tap();
  const clock = sheet(page).locator(".wave input");
  await clock.evaluate((e: HTMLInputElement) => ((e.value = "90000"), e.dispatchEvent(new Event("input", { bubbles: true }))));
  await page.waitForTimeout(500);
  await cover(1).tap();
  await expect(root(page)).toHaveAttribute("data-playing", "true");
  expect(Number(await clock.inputValue())).toBeGreaterThanOrEqual(90_000);
  await dock(page).getByRole("button", { name: "Pause" }).tap();
  await cover(1).focus();
  for (const i of [2, 3, 4, 5, 0]) {
    await page.keyboard.press("ArrowRight");
    await expect(cover(i)).toBeFocused();
    await on(page, i);
  }
  await expect(root(page)).toHaveAttribute("data-playing", "false");
  // The copies at the ends are nobody's to find.
  await expect(strip(page).getByRole("button")).toHaveCount(6);
});

test("the first action shares the address a computer should open", async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "share", { value: async (data: ShareData) => { document.documentElement.dataset.shared = data.url; } });
  });
  await page.goto("/");
  await live(page);
  await journey(page).getByRole("button", { name: "Share desktop link" }).tap();
  await expect(root(page)).toHaveAttribute("data-shared", "https://featherplay.candygoogy.dev/#download");
  // Nothing on the first screen is a file, which a phone couldn't open.
  const files = await page.evaluate(() => [...document.querySelectorAll<HTMLAnchorElement>("a[href]")].filter((a) => a.checkVisibility({ visibilityProperty: true, opacityProperty: true }) && a.getBoundingClientRect().top < innerHeight && /\.(exe|msi|AppImage)$/.test(a.href)).length);
  expect(files).toBe(0);
});

test("without a share sheet it copies the address, and says so without moving", async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "share", { value: undefined });
    Object.defineProperty(navigator, "clipboard", { value: { writeText: async (url: string) => { document.documentElement.dataset.copied = url; } } });
  });
  await page.goto("/");
  await live(page);
  const send = journey(page).locator("[data-send]");
  const says = { useInnerText: true };
  await expect(send).toHaveText("Copy desktop link", says);
  const box = await send.boundingBox();
  await send.tap();
  await expect(root(page)).toHaveAttribute("data-copied", "https://featherplay.candygoogy.dev/#download");
  await expect(send).toHaveText("Link copied", says);
  await expect(journey(page).locator(".pass [role=status]")).toHaveText("Link copied");
  // (Once the press has let go of it.)
  await expect.poll(() => send.boundingBox()).toEqual(box);
  await expect(send).toHaveText("Copy desktop link", { ...says, timeout: 4000 });
  expect(await send.boundingBox()).toEqual(box);
});

test("the header keeps one shape down the whole page, with a ground once the page is under it", async ({ page }) => {
  await page.goto("/");
  await live(page);
  const bar = page.locator("[data-site-bar]");
  const parts = () => bar.locator(".brand, [data-theme-toggle], [data-secs]").evaluateAll((all) => all.map((e) => Object.values(e.getBoundingClientRect().toJSON()).map(Math.round).join()));
  const first = await parts();
  expect(first).toHaveLength(3);
  await expect(bar).not.toHaveAttribute("data-solid", /.*/);
  for (const id of ["app", "lyrics", "questions"]) {
    await page.evaluate((id) => document.getElementById(id)!.scrollIntoView(), id);
    await page.waitForTimeout(400);
    expect(await parts(), id).toEqual(first);
    await expect(bar, id).toHaveAttribute("data-solid", "");
  }
  await to(page, 0);
  await expect(bar).not.toHaveAttribute("data-solid", /.*/);
  // Its list has the opening's stops, and the files.
  await bar.locator("[data-secs]").tap();
  const list = page.getByRole("group", { name: "Sections" });
  await expect(list.getByRole("link", { name: "Files for your computer" })).toBeVisible();
  await list.getByRole("link", { name: "Inside the icon" }).tap();
  await expect(list).toBeHidden();
  await expect.poll(() => page.evaluate((t) => Math.abs(scrollY - t * (document.querySelector<HTMLElement>(".journey")!.offsetHeight - document.querySelector<HTMLElement>(".j-stage")!.offsetHeight)), stops[3])).toBeLessThan(2);
});

test("on a short phone a second tap on Sections closes the list without following a link", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 640 });
  await page.goto("/");
  await live(page);
  await to(page, stops[2]);
  const before = await scrolled(page);
  const button = page.locator("[data-secs]");
  const list = page.locator("#fly-secs");
  await button.tap();
  await expect(list).toBeVisible();
  await expect.poll(() => list.evaluate((e) => e.getAnimations().length)).toBe(0);
  const trigger = (await button.boundingBox())!;
  expect((await list.boundingBox())!.y).toBeGreaterThanOrEqual(trigger.y + trigger.height);
  expect(await list.evaluate((e) => e.scrollHeight - e.clientHeight)).toBeLessThanOrEqual(1);
  for (const link of await list.getByRole("link").all()) expect((await link.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  await button.tap();
  await expect(list).toBeHidden();
  expect(await scrolled(page)).toBe(before);
});

test("a cut-out and the system's own bar cover nothing of it, upright and on its side", async ({ page }) => {
  await page.goto("/");
  await live(page);
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Emulation.setSafeAreaInsetsOverride", { insets: { top: 47, bottom: 34 } });
  const box = async (s: string) => (await page.locator(s).boundingBox())!;
  await expect.poll(async () => (await box("[data-site-bar] .brand")).y).toBeGreaterThanOrEqual(47);
  let bar = await box(".dock-bar");
  expect(844 - bar.y - bar.height).toBeGreaterThanOrEqual(34);
  expect((await box(".journey h1")).y).toBeGreaterThan(105);
  const link = await box(".pass button");
  expect(link.y + link.height).toBeLessThan(bar.y - 8);
  await open(page);
  expect((await box("#player")).y).toBeGreaterThanOrEqual(47 + 8);
  const play = await box("#player .transport .pp");
  expect(844 - play.y - play.height).toBeGreaterThanOrEqual(34);
  await page.keyboard.press("Escape");
  await expect(sheet(page)).toBeHidden();
  await page.setViewportSize({ width: 740, height: 360 });
  await cdp.send("Emulation.setSafeAreaInsetsOverride", { insets: { left: 47, right: 47, bottom: 21 } });
  await expect.poll(async () => (await box("[data-site-bar] .brand")).x).toBeGreaterThanOrEqual(47);
  bar = await box(".dock-bar");
  expect(bar.x).toBeGreaterThanOrEqual(47);
  expect(bar.x + bar.width).toBeLessThanOrEqual(740 - 47);
  // (Large letters are set a hair out, to stand over the lines below.)
  expect((await box(".journey h1")).x).toBeGreaterThanOrEqual(47 - 3);
  expect((await box("#app-title")).x).toBeGreaterThanOrEqual(47 - 3);
});

test("on its side a short phone keeps the menu and both sheets clear of the cut-out", async ({ page }) => {
  await page.setViewportSize({ width: 640, height: 360 });
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Emulation.setSafeAreaInsetsOverride", { insets: { left: 47, right: 47, bottom: 21 } });
  await page.goto("/");
  const clear = async (selector: string) => {
    const control = page.locator(selector);
    await expect(control).toBeVisible();
    const box = (await control.boundingBox())!;
    expect(box.x, selector).toBeGreaterThanOrEqual(47);
    expect(box.x + box.width, selector).toBeLessThanOrEqual(640 - 47);
  };
  await clear("[data-secs]");
  await page.locator("[data-secs]").tap();
  await clear("#fly-secs");
  await page.locator('#fly-secs [href="#download"]').tap();
  await clear("[data-detail-close]");
  await page.locator("[data-detail-close]").tap();
  await open(page);
  await clear("#player [data-close]");
  await clear("#player [data-credits]");
});

test("a turned phone past 761 px has the picture from edge to edge, under its notch, and the rest clear of it", async ({ page }) => {
  await page.setViewportSize({ width: 844, height: 390 });
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Emulation.setSafeAreaInsetsOverride", { insets: { left: 47, right: 47, bottom: 21 } });
  await page.goto("/");
  await live(page);
  const across = (what: string) => journey(page).locator(what).evaluate((e) => [e.getBoundingClientRect().left, e.getBoundingClientRect().right]);
  for (const what of [".view", "canvas", ".shade"]) expect(await across(what), what).toEqual([0, 844]);
  expect(await across(".j-stage")).toEqual([47, 797]);
  expect((await across("h1"))[0]).toBeGreaterThanOrEqual(47 - 3);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(844);
});

// Safari on an iPhone tells of the home indicator only once its own bar has gone, and the screen is taller then.
for (const [width, small, large] of [[375, 629, 712], [390, 664, 745], [430, 746, 833]]) {
  test(`the browser's bars going and coming move nothing on the page (${width} wide, ${small} to ${large} high)`, async ({ page }) => {
    // (No browser under test has bars of its own: the units that go by them get their sizes here.)
    await page.route("**/*.css", async (route) => {
      const response = await route.fetch();
      const px = (unit: string, of: number) => [new RegExp(`(\\d*\\.?\\d+)${unit}\\b`, "g"), (_: string, n: string) => `${(Number(n) * of) / 100}px`] as const;
      await route.fulfill({ response, body: (await response.text()).replace(...px("svh", small)).replace(...px("lvh", large)) });
    });
    const cdp = await page.context().newCDPSession(page);
    const bars = async (out: boolean) => {
      await page.setViewportSize({ width, height: out ? small : large });
      await cdp.send("Emulation.setSafeAreaInsetsOverride", { insets: { bottom: out ? 0 : 34 } });
      await expect.poll(() => page.locator(".journey .dock").evaluate((e) => parseFloat(getComputedStyle(e).paddingBottom))).toBe(out ? 12 : 34);
    };
    const places = () => page.evaluate(() => {
      const stage = document.querySelector(".j-stage")!.getBoundingClientRect().top;
      const at = (selector: string, from: number) => Math.round(document.querySelector(selector)!.getBoundingClientRect().top - from);
      return Object.fromEntries([
        ...[".journey h1", ".pass button", ".speck", ".stop.tray h2", ".refrain .couplet", ".crate .reel button", ".crate .readout", ".invitation a"].map((s) => [s, at(s, stage)]),
        ...["#app", "[data-shape-switch]", "#light", "#lyrics", "#yours", "[data-cards]", "#questions", "#download"].map((s) => [s, at(s, -scrollY)]),
      ]);
    });
    await page.setViewportSize({ width, height: small });
    await page.goto("/");
    await live(page);
    await bars(true);
    // (All of it seen once: a section not yet drawn has a guessed height.)
    await page.evaluate(async () => {
      for (let y = 0; y < document.documentElement.scrollHeight; y += 500) {
        scrollTo(0, y);
        await new Promise((r) => setTimeout(r, 50));
      }
      scrollTo(0, 0);
    });
    await settled(page);
    const before = await places();
    await bars(false);
    expect(await places()).toEqual(before);
    await bars(true);
    expect(await places()).toEqual(before);
  });
}

for (const [width, height] of [[320, 600], [360, 740], [390, 844], [430, 932], [760, 1024]]) {
  test(`at ${width} by ${height} every stop has room for its words and a finger, with any of the songs`, async ({ page }) => {
    test.setTimeout(60_000);
    await page.setViewportSize({ width, height });
    await page.goto("/");
    await live(page);
    /** What of these is off the screen, under the header or the dock, or too small for a finger. */
    const wrong = (at: string, selectors: string[]) =>
      page.evaluate(([at, selectors]) => {
        const out: string[] = [];
        const foot = document.querySelector(".dock-bar")!.getBoundingClientRect().top;
        for (const s of selectors) {
          const all = [...document.querySelectorAll<HTMLElement>(`.journey ${s}`)].filter((e) => e.getBoundingClientRect().width);
          if (!all.length) out.push(`${at}: no ${s}`);
          for (const e of all) {
            const b = e.getBoundingClientRect();
            const said = `${at}: ${s} ${[b.left, b.top, b.right, b.bottom].map(Math.round)}`;
            if (b.left < 0 || b.right > innerWidth || b.top < 57 || b.bottom > foot) out.push(said);
            if (e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).display !== "inline" && !e.matches(".sound")) out.push(`${said} cut`);
            if (e.matches("a, button") && (b.height < 43.5 || b.width < 43.5)) out.push(`${said} small`);
          }
        }
        if (document.documentElement.scrollWidth > innerWidth) out.push(`${at}: the page is ${document.documentElement.scrollWidth} wide`);
        return out;
      }, [at, selectors] as const);
    const found: string[] = [];
    found.push(...(await wrong("opening", ["h1", ".promise", ".pass button"])));
    await to(page, stops[1]);
    found.push(...(await wrong("tray", [".tray h2", ".tray p"])));
    await to(page, stops[2]);
    found.push(...(await wrong("memory", [".icon h2", ".icon p"])));
    for (const song of songs) {
      await to(page, stops[3]);
      found.push(...(await wrong(`inside, ${song.title}`, [".refrain .levels", ".refrain .couplet > *"])));
      await to(page, 1);
      found.push(...(await wrong(`songs, ${song.title}`, [".crate .readout", ".crate .credit a", ".invitation > *"])));
      await dock(page).getByRole("button", { name: "Next song" }).tap();
    }
    expect(found).toEqual([]);
    const small = () => page.locator(".dock button, [data-site-bar] :is([data-secs], [data-theme-toggle])").evaluateAll((all) => all.map((e) => e.getBoundingClientRect()).filter((b) => b.width < 44 || b.height < 44).length);
    // (Once the last tap has let go: a pressed button is a little smaller.)
    await expect.poll(small).toBe(0);
  });

  test(`at ${width} by ${height} the sheet has all of any song and any line, and nothing in it moves with them`, async ({ page }) => {
    test.setTimeout(60_000);
    await page.setViewportSize({ width, height });
    await page.goto("/");
    await live(page);
    await open(page);
    const look = () =>
      sheet(page).evaluate((e) => {
        const box = (s: string) => {
          const b = e.querySelector(s)!.getBoundingClientRect();
          return [b.left, b.top, b.right, b.bottom].map(Math.round);
        };
        const cut = [...e.querySelectorAll<HTMLElement>(".readout, .couplet > *, .readout small")].filter((x) => x.scrollWidth > x.clientWidth + 1).map((x) => x.textContent);
        const words = [...e.querySelectorAll(".couplet > *")].map((x) => x.getBoundingClientRect().bottom);
        return { still: [e, ...e.querySelectorAll(".wave, .transport button")].map((x) => Object.values(x.getBoundingClientRect().toJSON()).map(Math.round).join()), cut, over: Math.max(0, ...words) > box(".clock")[1] + 2, scrolls: e.scrollHeight > e.clientHeight + 1 };
      });
    const first = await look();
    for (const song of songs) {
      const cues = [...song.lyrics].sort((a, b) => b.line.length - a.line.length).slice(0, 4).map((l) => l.atMs);
      for (const ms of cues.length ? [0, ...cues] : [0]) {
        await sheet(page).locator(".wave input").evaluate((e: HTMLInputElement, ms) => ((e.value = String(ms)), e.dispatchEvent(new Event("input", { bubbles: true }))), ms);
        await expect.poll(look, `${song.title} at ${ms}`).toEqual({ ...first, cut: [], over: false });
      }
      await sheet(page).getByRole("button", { name: "Next song" }).tap();
      await expect(sheet(page).locator("[data-bind=title]")).not.toHaveText(song.title);
    }
    if (height >= 685) expect(first.scrolls).toBe(false);
  });
}

test("nothing shifts from the load through play, another song, the sheet and the way down", async ({ page }) => {
  await headlineFont(page);
  await page.addInitScript(() => {
    const w = window as unknown as { moved: string[] };
    w.moved = [];
    new PerformanceObserver((list) => {
      for (const e of list.getEntries() as (PerformanceEntry & { value: number; sources: { node: Element | null }[] })[])
        if (!(window as unknown as { ownFont: (e: PerformanceEntry) => boolean }).ownFont(e)) w.moved.push(`${e.value.toFixed(4)} ${e.sources.map((s) => `${s.node?.nodeName}.${s.node instanceof Element ? s.node.className : ""}`)}`);
    }).observe({ type: "layout-shift", buffered: true });
  });
  const moved = () => page.evaluate(() => (window as unknown as { moved: string[] }).moved);
  await page.goto("/");
  await live(page);
  await page.waitForTimeout(500);
  expect(await moved()).toEqual([]);
  for (const t of stops) {
    await to(page, t);
    await dock(page).getByRole("button", { name: "Play", exact: true }).tap();
    await page.waitForTimeout(150);
    await dock(page).getByRole("button", { name: "Next song" }).tap();
    await page.waitForTimeout(150);
    await dock(page).getByRole("button", { name: "Pause" }).tap();
    await open(page);
    await page.keyboard.press("Escape");
    await expect(sheet(page)).toBeHidden();
  }
  expect(await moved()).toEqual([]);
});

test("the player and its sheet work where the stage can't run", async ({ page }) => {
  const plain = async (why: string) => {
    await expect(dock(page), why).not.toHaveAttribute("inert", /.*/);
    await expect(root(page), why).not.toHaveAttribute("data-journey", /.*/);
    for (const name of ["Tuck it in the tray.", memoryHeading]) await expect(page.getByRole("heading", { name }), why).toBeVisible();
    await expect(journey(page).locator("[data-stop] > img"), why).toHaveCount(3);
    // (The next song waits as this one did.)
    await dock(page).getByRole("button", { name: "Next song" }).tap();
    await on(page, 1);
    await expect(root(page), why).toHaveAttribute("data-playing", "false");
    await dock(page).getByRole("button", { name: "Play", exact: true }).tap();
    await expect(root(page), why).toHaveAttribute("data-playing", "true");
    await open(page);
    await sheet(page).getByRole("button", { name: "Pause" }).tap();
    await expect(root(page), why).toHaveAttribute("data-playing", "false");
    await sheet(page).getByRole("button", { name: "Close player" }).tap();
    await expect(sheet(page), why).toBeHidden();
    await strip(page).scrollIntoViewIfNeeded();
    await expect(strip(page).locator('[aria-pressed="true"]'), why).toBeInViewport();
    await expect.poll(() => middle(page, ".crate .reel"), why).toMatchObject({ song: songs[1].id });
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), why).toBe(0);
  };
  // On its side, and upright without the height.
  for (const [width, height] of [[680, 374], [360, 560]]) {
    await page.setViewportSize({ width, height });
    await page.goto("/");
    await plain(`${width}x${height}`);
  }
  await page.setViewportSize({ width: 390, height: 844 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  await plain("reduced motion");
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await page.addInitScript(() => delete (window as Partial<Window & typeof globalThis>).WebGL2RenderingContext);
  await page.goto("/");
  await plain("no WebGL2");
});

test("a phone turned on its side has the plain page at the same stop, and the stage again when it's turned back", async ({ page }) => {
  await page.goto("/");
  await live(page);
  await dock(page).getByRole("button", { name: "Next song" }).tap();
  const at: [string, number][] = [[".opening h1", stops[0]], [".tray", stops[1]], [".icon", stops[2]], [".inside > img", stops[3]], [".crate .reel", 1]];
  for (const [what, t] of at) {
    await page.setViewportSize({ width: 390, height: 844 });
    await live(page);
    await to(page, t);
    await page.setViewportSize({ width: 740, height: 360 });
    await expect(root(page), what).not.toHaveAttribute("data-journey", /.*/);
    await expect(journey(page).locator(what), what).toBeInViewport({ ratio: 0.3 });
    await page.setViewportSize({ width: 390, height: 844 });
    await live(page);
    await expect.poll(() => page.evaluate(() => scrollY / (document.querySelector<HTMLElement>(".journey")!.offsetHeight - document.querySelector<HTMLElement>(".j-stage")!.offsetHeight)), what).toBeCloseTo(t, 1);
  }
  await on(page, 1);
  // The browser's own bars coming and going are neither a turn nor a reason to move.
  await to(page, stops[2]);
  const y = await scrolled(page);
  for (const height of [760, 700, 844]) {
    await page.setViewportSize({ width: 390, height });
    await page.waitForTimeout(150);
    await live(page);
    expect(await scrolled(page), `${height}`).toBe(y);
  }
});

for (const [width, height] of [[390, 844], [430, 932]]) {
  test(`a phone of ${width} by ${height} that is past a phone's width on its side keeps its stop there and back`, async ({ page }) => {
    await page.goto("/");
    await live(page);
    await dock(page).getByRole("button", { name: "Next song" }).tap();
    /** The place in the journey, and how far past its end in screens. */
    const place = () => page.evaluate(() => {
      const el = document.querySelector<HTMLElement>(".journey")!;
      const tall = el.querySelector<HTMLElement>(".j-stage")!.offsetHeight;
      const at = scrollY / (el.offsetHeight - tall);
      return +(at > 1 ? 1 + (scrollY - (el.offsetHeight - tall)) / tall : at).toFixed(2);
    });
    const turn = async (w: number, h: number) => {
      await page.setViewportSize({ width: w, height: h });
      await expect.poll(() => page.evaluate(() => innerWidth)).toBe(w);
      await live(page);
    };
    for (const t of stops) {
      await to(page, t);
      await turn(height, width);
      await expect.poll(place, `${t} on its side`).toBeCloseTo(t, 1);
      await turn(width, height);
      await expect.poll(place, `${t} back again`).toBeCloseTo(t, 1);
      // And it stays there.
      await page.waitForTimeout(300);
      expect(await place(), `${t}, later`).toBeCloseTo(t, 1);
    }
    await on(page, 1);
    // Moved on by hand past the player at the end, it isn't taken back to it.
    await page.evaluate(() => scrollTo(0, document.querySelector<HTMLElement>(".journey")!.offsetHeight + 900));
    await page.waitForTimeout(300);
    const y = await scrolled(page);
    await turn(width, height - 60);
    await page.waitForTimeout(300);
    expect(await scrolled(page)).toBe(y);
  });
}

/** How far the app's heading is under the header's solid ground and its fade (Bar.astro). */
const headed = (page: Page) =>
  page.evaluate(() => document.querySelector("#app-title")!.getBoundingClientRect().top - document.querySelector("[data-site-bar]")!.getBoundingClientRect().height - 18);
const lands = async (page: Page, way: string) => {
  await expect.poll(() => page.evaluate(() => Math.abs(document.querySelector("#app")!.getBoundingClientRect().top)), way).toBeLessThan(130);
  await page.waitForTimeout(300);
  await expect.poll(() => headed(page), way).toBeGreaterThanOrEqual(4);
  expect(await headed(page), way).toBeLessThan(24);
};
for (const [width, height] of [[360, 740], [390, 844], [430, 932]]) {
  test(`every way to the app shows its whole heading, clear of the header, at ${width} by ${height}`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await page.goto("/");
    await live(page);
    await to(page, 1);
    await journey(page).locator(".crate").getByRole("link", { name: /^Try the app/ }).tap();
    await lands(page, "Try the app");
    await to(page, stops[1]);
    await page.locator("[data-site-bar] [data-secs]").tap();
    await page.getByRole("group", { name: "Sections" }).getByRole("link", { name: "The app" }).tap();
    await lands(page, "the menu");
    await page.goto("/credits");
    await page.goto("/#app");
    await lands(page, "the address");
  });
}
test("the way to the app is clear of the header under a cut-out too, and with reduced motion", async ({ page }) => {
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Emulation.setSafeAreaInsetsOverride", { insets: { top: 47, bottom: 34 } });
  await page.goto("/#app");
  await lands(page, "with a cut-out");
  await cdp.send("Emulation.setSafeAreaInsetsOverride", { insets: {} });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  await journey(page).locator(".crate").getByRole("link", { name: /^Try the app/ }).tap();
  await lands(page, "reduced motion");
});

// (The width, the height, what the system covers at the top and the foot, and whether the opening is the
// pinned one there: it is wherever its parts have the room.)
for (const [width, height, top, bottom, pinned] of [
  [320, 600, 0, 0, true], [390, 600, 0, 0, true], [360, 664, 0, 0, true], [360, 740, 47, 34, true], [390, 844, 47, 34, true], [430, 700, 0, 0, true],
  [470, 600, 0, 0, false], [430, 625, 0, 0, false], [390, 600, 47, 34, false], [360, 640, 47, 34, false], [390, 665, 47, 34, false],
] as const) {
  test(`at ${width} by ${height}${top ? " with a cut-out and the system's bar" : ""} the opening is ${pinned ? "pinned, with room round its words and buttons" : "the plain page"}`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Emulation.setSafeAreaInsetsOverride", { insets: { top, bottom } });
    await page.goto("/");
    await expect(dock(page)).not.toHaveAttribute("inert", /.*/);
    // Before the first paint and by the page's own script alike.
    if (!pinned) {
      await expect(root(page)).not.toHaveAttribute("data-journey", /.*/);
      // Where the page flows the covers keep their size.
      expect(await strip(page).evaluate((e) => (e.children[2] as HTMLElement).offsetWidth)).toBeCloseTo(Math.min(0.58 * width, 0.28 * height), -1);
      return;
    }
    await live(page);
    const box = async (s: string) => (await page.locator(s).first().boundingBox())!;
    const foot = (await box(".dock-bar")).y;
    // The monitor's top edge is .91 of its scale (.48 at least) of the width above the icon (journey.ts, fit).
    const words = await box(".journey .promise");
    const icon = (await page.locator(".speck").evaluate((e: HTMLElement) => e.offsetTop)) - 12;
    expect(icon - 0.91 * 0.48 * width - words.y - words.height, "the words over the monitor").toBeGreaterThan(3);
    await to(page, 1);
    for (const song of songs) {
      const [pen, action] = [await box(".crate .aside .pencil"), await box(".crate .invitation")];
      expect(pen.y, `${song.title}: the note under the header`).toBeGreaterThanOrEqual(top + 58);
      expect(foot - action.y - action.height, `${song.title}: the buttons over the player`).toBeGreaterThanOrEqual(12);
      expect(action.height).toBeGreaterThanOrEqual(48);
      await dock(page).getByRole("button", { name: "Next song" }).tap();
    }
  });
}

test("Tab goes along the covers and on without touching the song or its clock, playing or paused", async ({ page }) => {
  // (Each step waits for the row to come to rest: that is what used to choose.)
  test.setTimeout(90_000);
  await page.goto("/");
  await live(page);
  const clock = sheet(page).locator(".wave input");
  const title = page.locator(".dock [data-bind=title]");
  const first = songs[0].title;
  const names = (row: string) => page.evaluate((row) => (document.activeElement!.closest(row) ? document.activeElement!.getAttribute("aria-label") : ""), row);
  const walk = async (row: string, keys: string[]) => {
    const seen = new Set<string>();
    for (const [i, key] of keys.entries()) {
      await page.keyboard.press(key);
      await page.waitForTimeout(450);
      seen.add((await names(row)) ?? "");
      expect(await title.textContent(), `${row}: ${key} ${i + 1}`).toBe(first);
    }
    return [...seen].filter(Boolean);
  };
  const start = Number(await clock.inputValue());
  await open(page);
  // Paused: the way through the covers, round the sheet, and back.
  expect(await walk("#player .reel", Array(8).fill("Tab"))).toHaveLength(6);
  expect(await walk("#player .reel", Array(6).fill("Shift+Tab"))).not.toHaveLength(0);
  expect(Number(await clock.inputValue())).toBe(start);
  // With the focus gone on the row is back at the song.
  await sheet(page).getByRole("button", { name: "Next song" }).focus();
  await expect.poll(async () => { const { song, off } = await middle(page, "#player .reel"); return song === songs[0].id && off < 1.5; }).toBe(true);
  // Playing.
  await sheet(page).getByRole("button", { name: "Play", exact: true }).tap();
  await expect(root(page)).toHaveAttribute("data-playing", "true");
  await sheet(page).getByRole("button", { name: "Close player" }).focus();
  await walk("#player .reel", Array(7).fill("Tab"));
  expect(Number(await clock.inputValue())).toBeGreaterThanOrEqual(start);
  await expect(root(page)).toHaveAttribute("data-playing", "true");
  await sheet(page).getByRole("button", { name: "Pause" }).tap();
  await page.keyboard.press("Escape");
  await expect(sheet(page)).toBeHidden();
  // The row on the page itself. An arrow goes on from the cover that has the focus, and is a choice.
  await to(page, 1);
  await strip(page).getByRole("button").first().focus();
  await walk(".crate .reel", ["Tab", "Tab"]);
  await page.keyboard.press("ArrowRight");
  await on(page, 3);
  // A swipe still chooses after all that.
  await page.waitForTimeout(600);
  await drag(page, await centre(page, ".crate .reel"), { x: -190 }, 250);
  await on(page, 4);
});

test("an address or a reload in the middle of the journey is at that place at once", async ({ page }) => {
  await page.goto("/#journey-memory");
  await live(page);
  await expect.poll(() => journey(page).locator(".icon").evaluate((e) => Number(getComputedStyle(e).opacity))).toBe(1);
  const y = await scrolled(page);
  expect(y).toBeGreaterThan(1500);
  await page.reload();
  await live(page);
  await expect.poll(() => scrolled(page)).toBe(y);
  await expect.poll(() => journey(page).locator(".icon").evaluate((e) => Number(getComputedStyle(e).opacity))).toBe(1);
  await expect(page.getByRole("heading", { name: memoryHeading })).toBeInViewport();
});

test("the player asked for before its script has come opens once it has, unless something else was pressed since", async ({ page }) => {
  for (const [then, opens] of [[null, true], ["Next song", false]] as const) {
    let come = () => {};
    const held = new Promise<void>((r) => (come = r));
    await page.route(/\/_astro\/phone\.[^/]+\.js$/, async (r) => (await held, r.continue()));
    const asked = page.waitForRequest(/\/_astro\/phone\.[^/]+\.js$/);
    await page.goto("/", { waitUntil: "commit" });
    await asked;
    await live(page);
    await dock(page).getByRole("button", { name: /^Open player/ }).tap();
    if (then) await dock(page).getByRole("button", { name: then }).tap();
    await expect(sheet(page)).toBeHidden();
    come();
    // (The row's copies are made as the script starts.)
    await expect(page.locator("#player .reel [aria-hidden]").first()).toBeAttached();
    if (opens) await expect(sheet(page)).toBeVisible();
    else await expect(sheet(page)).toBeHidden();
    await page.unrouteAll({ behavior: "wait" });
  }
});

test("the link, a choice under the window and a row pressed before the script has come are answered once it has", async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "share", { value: undefined });
    Object.defineProperty(navigator, "clipboard", { value: { writeText: async (said: string) => void (document.documentElement.dataset.copied = said) } });
  });
  const early = async (path: string, press: () => Promise<void>) => {
    let come = () => {};
    const held = new Promise<void>((r) => (come = r));
    await page.route(/\/_astro\/phone\.[^/]+\.js$/, async (r) => (await held, r.continue()));
    await page.goto("about:blank");
    await page.goto(path, { waitUntil: "commit" });
    await live(page);
    await press();
    come();
    await expect(page.locator("#player .reel [aria-hidden]").first()).toBeAttached();
    await page.unrouteAll({ behavior: "wait" });
  };
  await early("/", () => journey(page).locator(".pass button").tap());
  await expect(root(page)).toHaveAttribute("data-copied", /#download$/);
  await early("/#app", () => page.locator("#after-app label").filter({ has: page.getByRole("radio", { name: "Tray" }) }).tap());
  await expect(page.locator("[data-window]")).toHaveAttribute("data-minimised", "");
  await expect(page.getByRole("radio", { name: "Tray" })).toBeChecked();
  await early("/#light", () => page.locator("[data-all-rows]").tap());
  await expect(page.getByRole("dialog", { name: "All measurements" })).toBeVisible();
});

test("where the player's script didn't come, the next press asks for it again", async ({ page }) => {
  let refused = 0;
  await page.route(/\/_astro\/phone\.[^/]+\.js$/, (r) => (refused++ ? r.continue() : r.abort()));
  await page.goto("/");
  await live(page);
  await expect.poll(() => refused).toBe(1);
  await open(page);
});

test("the app's window, put in the tray, comes back from the choices under it: the header has no tray", async ({ page }) => {
  await page.goto("/#app");
  const win = page.locator("[data-window]");
  await expect(win).toBeVisible();
  await expect(page.locator("[data-site-bar] [data-tray]")).toBeHidden();
  const pick = async (name: string) => {
    const choice = page.locator("#after-app label").filter({ has: page.getByRole("radio", { name, exact: true }) });
    const box = (await choice.boundingBox())!;
    expect(Math.min(box.width, box.height), name).toBeGreaterThanOrEqual(44);
    await choice.tap();
    await expect(page.getByRole("radio", { name, exact: true })).toBeChecked();
  };
  await pick("Tray");
  await expect(win).toHaveAttribute("data-minimised", "");
  await expect(win).toBeHidden();
  await pick("Player");
  await expect(win).not.toHaveAttribute("data-minimised", /.*/);
  await expect(win).toBeVisible();
});

test("past a phone's width the player is the desktop's, with the song it had", async ({ page }) => {
  await page.goto("/");
  await live(page);
  await dock(page).getByRole("button", { name: "Next song" }).tap();
  await open(page);
  await page.setViewportSize({ width: 1024, height: 844 });
  await expect(sheet(page)).toBeHidden();
  await expect(page.locator(".dock-bar")).toBeHidden();
  await to(page, 1);
  await expect(journey(page).locator(".deck [data-bind=title]")).toHaveText(songs[1].title);
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(page.locator(".dock-bar")).toBeVisible();
  await on(page, 1);
});

test.describe("without script", () => {
  test.use({ javaScriptEnabled: false });
  test("the page has its words, pictures, songs and the link, and no control that would do nothing", async ({ page }) => {
    await page.goto("/");
    await expect(page.locator(".dock-bar")).toBeHidden();
    await expect(sheet(page)).toBeHidden();
    await expect(journey(page).getByRole("link", { name: "Get the desktop link" })).toHaveAttribute("href", "#download");
    await expect(journey(page).locator(".pass button")).toBeHidden();
    await expect(journey(page).locator(".crate")).toBeHidden();
    for (const song of songs) await expect(journey(page).locator(".sleeves").getByText(song.title.replace(" (Harmony)", ""))).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0);
  });
  test("the link to the app shows its whole heading", async ({ page }) => {
    await page.goto("/");
    await journey(page).locator(".deck-foot").getByRole("link", { name: /^Try the app/ }).tap();
    await expect.poll(() => headed(page)).toBeLessThan(24);
    expect(await headed(page)).toBeGreaterThanOrEqual(4);
  });
});

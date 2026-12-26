import type { Page } from "@playwright/test";
import { faqGroups } from "../src/data/faq";
import { songs } from "../src/data/songs";
import { expect, test } from "./test";
import { headlineFont, laidOut } from "./helpers";
import { aimLine, opening } from "./set";
import { live, root, to } from "./stage";

// The page below the opening on a phone: the app's windows driven by the dock, the sheet that has
// the details, the link for the computer, a song's lines, the cards, and turning to a desktop's
// width and back. The opening, the dock and the player's own sheet are in phone.spec.ts.
test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

const sheet = (page: Page) => page.locator("[data-detail-sheet]");
const dock = (page: Page) => page.locator(".dock-bar");
const scrolled = (page: Page) => page.evaluate(() => Math.round(scrollY));
const still = (page: Page) => expect.poll(() => sheet(page).evaluate((e) => e.getAnimations().length)).toBe(0);

test.beforeEach(async ({ page }) => {
  await page.route("**/music/**", (r) => r.abort());
});

/** What on the screen would take a song on or say where it is, wherever it belongs. */
const transports = (page: Page) =>
  page.evaluate(() => {
    const seen = (e: Element) => {
      const b = e.getBoundingClientRect();
      return b.width > 0 && b.bottom > 0 && b.top < innerHeight && b.right > 0 && b.left < innerWidth && e.checkVisibility({ opacityProperty: true, visibilityProperty: true });
    };
    const next = [...document.querySelectorAll("button")].filter((b) => /^next( song)?$/i.test(b.ariaLabel ?? "") && seen(b));
    const bars = [...document.querySelectorAll("[data-replica] .bar")].filter(seen);
    return [...new Set([...bars, ...next.map((b) => b.closest("#player, .dock-bar, .bar") ?? b.parentElement!)])].map((b) => b.id || b.classList[0]);
  });

for (const scheme of ["dark", "light"] as const)
  test(`one song bar on the screen all the way down, and nothing shifts or runs wide (${scheme})`, async ({ page }) => {
    test.setTimeout(90_000);
    const songsAsked: string[] = [];
    page.on("request", (r) => r.url().includes("/music/") && songsAsked.push(r.url()));
    await headlineFont(page);
    await page.addInitScript(() => {
      const w = window as unknown as { moved: string[]; ownFont: (e: PerformanceEntry) => boolean };
      w.moved = [];
      new PerformanceObserver((list) => {
        for (const e of list.getEntries() as (PerformanceEntry & { value: number; sources: { node: Element | null }[] })[])
          if (!w.ownFont(e)) w.moved.push(`${e.value.toFixed(4)} ${e.sources.map((s) => (s.node instanceof Element ? s.node.outerHTML.slice(0, 80) : ""))}`);
      }).observe({ type: "layout-shift", buffered: true });
    });
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto("/");
    await live(page);
    const walk = async (what: string) => {
      await page.evaluate(() => scrollTo({ top: 0, behavior: "instant" }));
      for (let end = false; !end; ) {
        end = await page.evaluate(() => {
          scrollBy({ top: innerHeight / 3, behavior: "instant" });
          return scrollY + innerHeight >= document.documentElement.scrollHeight - 2;
        });
        await page.waitForTimeout(40);
        expect(await transports(page), `${what}, at ${await scrolled(page)}`).toEqual(["dock-bar"]);
        expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0);
      }
    };
    await walk("on the player");
    expect(songsAsked, "no song before Play").toEqual([]);
    // Whatever the app's window shows.
    for (const name of ["Up next", "Lyrics", "Tray"]) {
      await page.locator("#after-app label").filter({ has: page.getByRole("radio", { name, exact: true }) }).tap();
      await page.waitForTimeout(500);
      await page.locator("#app").scrollIntoViewIfNeeded();
      expect(await transports(page), name).toEqual(["dock-bar"]);
    }
    expect(await page.evaluate(() => (window as unknown as { moved: string[] }).moved)).toEqual([]);
    // The player's sheet takes the dock's place while it's there.
    await page.getByRole("region", { name: "Music player" }).getByRole("button", { name: /^Open player/ }).tap();
    await expect(page.locator("#player")).toBeVisible();
    await expect(dock(page)).toBeHidden();
    await expect.poll(() => transports(page)).toEqual(["player"]);
    await page.keyboard.press("Escape");
    await expect(dock(page)).toBeVisible();
  });

for (const scheme of ["dark", "light"] as const)
  test(`the window goes from each choice to every other in one step, never empty (${scheme})`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto("/#app");
    await live(page);
    await expect(page.locator("[data-window]")).toHaveClass(/placed/);
    // Every picture of the first 300 ms after a choice: what the switch, the words under it and the
    // window say, and how much of what the window shows is there. The switch answers in the first; the
    // window and its words are whole as they were for a picture or two, then whole as asked.
    const bad = await page.evaluate(async () => {
      const frame = () => new Promise(requestAnimationFrame);
      const root = document.querySelector<HTMLElement>("[data-window] [data-replica]")!;
      const tray = document.querySelector<HTMLElement>("[data-win-gone]")!;
      const say = document.querySelector<HTMLElement>("[data-tour-say]")!;
      const input = (v: string) => document.querySelector<HTMLInputElement>(`[data-shape-switch] input[value="${v}"]`)!;
      const there = (el: Element, top: Element) => {
        let o = el.getClientRects().length ? 1 : 0;
        for (let e: Element | null = el; e && e !== top.parentElement; e = e.parentElement) o *= Number(getComputedStyle(e).opacity);
        return o;
      };
      const parts: Record<string, string[]> = {
        narrow: ["[data-np-cover]", "[data-np-title]", ".stage-wash"],
        queue: [".queue", ".queue [data-tab-panel='next'] [data-row]", "[data-pane='home'] .page > *, [data-pane='home'] > *"],
        lyrics: ["[data-np-cover]", "[data-np-title]", ".stage-wash"],
      };
      const words: Record<string, RegExp> = { narrow: /^As narrow/, queue: /^Up next/, lyrics: /^The words/, tray: /^In the tray/ };
      const found: string[] = [];
      const all = Object.keys(words);
      for (const from of all)
        for (const to of all) {
          if (from === to) continue;
          input(from).click();
          for (const t = performance.now(); performance.now() - t < 700; ) await frame();
          const said: string[] = [];
          const seen = new MutationObserver(() => said.push(say.textContent!));
          seen.observe(say, { childList: true });
          input(to).click();
          let old = 0;
          for (const [t, n] = [performance.now(), { i: 0 }]; performance.now() - t < 300; n.i++) {
            await frame();
            const at = `${from} to ${to}, picture ${old + n.i}`;
            if (!input(to).checked) found.push(`${at}: the switch`);
            if (n.i === 0 && old < 2 && words[from].test(say.textContent!)) {
              for (const q of parts[from] ?? []) if (![...root.querySelectorAll(q)].some((el) => there(el, root) >= 0.99)) found.push(`${at}: ${q} gone before the window changes`);
              old++;
              n.i--;
              continue;
            }
            if (!words[to].test(say.textContent!)) found.push(`${at}: says ${say.textContent}`);
            for (const q of parts[to] ?? []) {
              const o = Math.max(0, ...[...root.querySelectorAll(q)].map((el) => there(el, root)));
              if (o < 0.99) found.push(`${at}: ${q} at ${o.toFixed(2)}`);
            }
            // Out of the tray as the view asked for, and the tray still there as it starts.
            if (from === "tray" && root.querySelector("[data-np-cover]")!.getAnimations().length) found.push(`${at}: the cover on its way from another view`);
            if (to === "tray" && Number(getComputedStyle(tray).opacity) < 0.99) found.push(`${at}: no desk under the window as it leaves`);
            if (from === "tray" && n.i === 0 && Number(getComputedStyle(tray).opacity) < 0.5) found.push(`${at}: the tray gone at once`);
          }
          seen.disconnect();
          if (said.length > 1) found.push(`${from} to ${to}: said ${said}`);
        }
      return found;
    });
    expect(bad).toEqual([]);
  });

test("the sheet opens from every row on its heading, keeps the focus, and gives it back however it's closed", async ({ page }) => {
  test.setTimeout(90_000);
  await page.goto("/");
  await live(page);
  await laidOut(page);
  const ways: Record<string, () => Promise<unknown>> = {
    Close: () => sheet(page).getByRole("button", { name: "Close" }).tap(),
    Escape: () => page.keyboard.press("Escape"),
    "a tap over it": () => page.touchscreen.tap(195, 20),
    "a pull on its header": async () => {
      const b = (await sheet(page).locator("header").boundingBox())!;
      const cdp = await page.context().newCDPSession(page);
      const send = (type: "touchStart" | "touchMove" | "touchEnd", y?: number) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: y === undefined ? [] : [{ x: b.x + b.width / 2, y }] });
      await send("touchStart", b.y + 20);
      for (let i = 1; i <= 6; i++) await send("touchMove", b.y + 20 + i * 20);
      // (At rest before it's lifted: a made-up finger's fling would take the next tap.)
      await page.waitForTimeout(120);
      await send("touchEnd");
      await cdp.detach();
    },
  };
  const rows: [string, string][] = [
    ["#light [data-all-rows]", "All measurements"],
    ["[data-detail=folders]", "What’s in the folders"],
    ["[data-detail=lyrics]", opening.title],
    ["[data-detail=files]", "Desktop files"],
  ];
  for (const [i, [row, name]] of rows.entries()) {
    const opener = page.locator(row);
    await opener.scrollIntoViewIfNeeded();
    const y = await scrolled(page);
    // Every way from the first, one from each of the others.
    for (const [way, close] of i ? [Object.entries(ways)[i]] : Object.entries(ways)) {
      await opener.tap();
      await expect(sheet(page), `${name}, ${way}`).toHaveAccessibleName(name);
      await still(page);
      await expect(sheet(page).getByRole("heading", { name, exact: true })).toBeFocused();
      // Tab goes round in it, and never to the page under it.
      for (let t = 0; t < 4; t++) {
        await page.keyboard.press("Tab");
        expect(await sheet(page).evaluate((e) => e.contains(document.activeElement) || document.activeElement === document.body), `${name}: Tab ${t + 1}`).toBe(true);
      }
      expect(await sheet(page).evaluate((e) => e.scrollWidth - e.clientWidth)).toBe(0);
      await close();
      await expect(sheet(page), way).toBeHidden();
      await expect(opener, way).toBeFocused();
      expect(await scrolled(page), way).toBe(y);
    }
  }
  // A short pull lets it go back up.
  await page.locator(rows[0][0]).tap();
  await still(page);
  const top = (await sheet(page).boundingBox())!.y;
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: 195, y: top + 20 }] });
  await cdp.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x: 195, y: top + 55 }] });
  await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  await still(page);
  await expect.poll(async () => (await sheet(page).boundingBox())!.y).toBe(top);
});

test("the link for the computer goes the same way from the opening, the download and the footer: copied, or to take by hand where copying is refused", async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "share", { value: undefined });
    const w = window as unknown as { refuse: boolean; copied: string[] };
    w.copied = [];
    Object.defineProperty(navigator, "clipboard", { value: { writeText: async (t: string) => (w.refuse ? Promise.reject(new DOMException("No", "NotAllowedError")) : void w.copied.push(t)) } });
  });
  await page.goto("/");
  await live(page);
  await laidOut(page);
  const link = "https://featherplay.candygoogy.dev/#download";
  const buttons = page.locator("[data-send]");
  await expect(buttons).toHaveCount(3);
  await page.locator("footer").getByRole("button", { name: "Product" }).tap();
  for (const [i, button] of (await buttons.all()).entries()) {
    await page.evaluate(() => ((window as unknown as { refuse: boolean }).refuse = false));
    if (i) await button.scrollIntoViewIfNeeded();
    else await to(page, 0);
    const said = (await button.innerText()).trim();
    const width = (await button.boundingBox())!.width;
    await button.click();
    await expect(button).toHaveText("Link copied");
    await expect(button.locator("xpath=following-sibling::*[1]")).toHaveText("Link copied");
    expect((await button.boundingBox())!.width).toBeGreaterThanOrEqual(width - 0.5);
    await expect.poll(async () => (await button.innerText()).trim(), { timeout: 5000 }).toBe(said);
    await page.evaluate(() => ((window as unknown as { refuse: boolean }).refuse = true));
    await button.click();
    const field = sheet(page).getByRole("textbox", { name: "Desktop link" });
    await expect(field).toHaveValue(link);
    await expect(field).toBeFocused();
    expect(await field.evaluate((e: HTMLInputElement) => e.value.slice(e.selectionStart!, e.selectionEnd!))).toBe(link);
    await page.keyboard.press("Escape");
    await expect(sheet(page)).toBeHidden();
    await expect(button).toBeFocused();
  }
  expect(await page.evaluate(() => (window as unknown as { copied: string[] }).copied)).toEqual([link, link, link]);
});

test("a line plays from its words, on the page and from all of them, and the dock and the app's window follow", async ({ page }) => {
  await page.goto("/");
  await live(page);
  const { line } = aimLine();
  const lines = page.locator("#lyrics .lc-line");
  await page.locator("#lyrics").scrollIntoViewIfNeeded();
  // The one after the one being sung is in view: a tap takes the song there.
  const next = page.locator("#lyrics li:has(.lc-line[data-state=current]) + li .lc-line");
  await next.scrollIntoViewIfNeeded();
  const words = (await next.innerText()).trim();
  await next.tap();
  await expect(root(page)).toHaveAttribute("data-playing", "true");
  await expect(page.locator("#lyrics .lc-line[data-state=current]").first()).toContainText(words);
  await page.getByRole("button", { name: "Pause", exact: true }).filter({ visible: true }).tap();
  // Every line in the sheet, the sung one marked and in view.
  const all = page.getByRole("button", { name: "All lyrics" });
  await all.tap();
  const cues = sheet(page).locator(".cue");
  await expect(cues).toHaveCount(await lines.count());
  await expect(sheet(page).locator("[aria-current=true]")).toHaveCount(1);
  await expect(sheet(page).locator("[aria-current=true]")).toBeInViewport();
  const cue = cues.filter({ hasText: line.line }).first();
  await cue.scrollIntoViewIfNeeded();
  await cue.tap();
  await expect(sheet(page)).toBeHidden();
  await expect(all).toBeFocused();
  await expect(root(page)).toHaveAttribute("data-playing", "true");
  await expect(page.locator("#lyrics .lc-line[data-state=current]").first()).toContainText(line.line);
});

test("all the lyrics stay the playing song's: another song's come as it does, and one without any says so", async ({ page }) => {
  const next = songs[1];
  const bare = songs.findIndex((s) => !s.lyrics.length);
  await page.goto("/");
  await live(page);
  await page.locator("#lyrics").scrollIntoViewIfNeeded();
  const all = page.getByRole("button", { name: "All lyrics" });
  await all.tap();
  await expect(sheet(page).getByRole("heading")).toHaveText(songs[0].title);
  // The song changes under the sheet, as at a song's end.
  const skip = () => page.locator(".dock").getByRole("button", { name: "Next song", includeHidden: true }).evaluate((b: HTMLElement) => b.click());
  await skip();
  await expect(sheet(page).getByRole("heading")).toHaveText(next.title);
  const cues = sheet(page).locator(".cue");
  await expect(cues).toHaveCount(next.lyrics.length);
  const line = cues.nth(4);
  const words = (await line.locator("span").nth(1).innerText()).trim();
  await line.scrollIntoViewIfNeeded();
  await line.tap();
  await expect(sheet(page)).toBeHidden();
  await expect(page.locator(".dock [data-bind=title]").first()).toHaveText(next.title);
  await expect(page.locator("#lyrics .lc-line[data-state=current]").first()).toContainText(words);
  await all.tap();
  for (const song of songs.slice(2, bare + 1)) {
    await skip();
    await expect(sheet(page).getByRole("heading")).toHaveText(song.title);
  }
  await expect(sheet(page)).toContainText("No lyrics for this song.");
  await expect(cues).toHaveCount(0);
  await sheet(page).getByRole("button", { name: "Close" }).tap();
  // Closed, it stays closed at the next song.
  await skip();
  await page.waitForTimeout(300);
  await expect(sheet(page)).toBeHidden();
});

test("a link to a question opens its answer over the page, from the footer and from an address", async ({ page }) => {
  await page.goto("/");
  await live(page);
  await laidOut(page);
  const question = (id: string) => faqGroups.flatMap((g) => g.items).find((f) => f.id === id)!.q;
  const foot = page.locator("footer");
  await foot.getByRole("button", { name: "Help" }).tap();
  const link = foot.getByRole("link", { name: "Uninstalling" });
  // (Its list takes a moment to open.)
  await expect.poll(() => foot.locator("#foot-help-links").evaluate((e) => e.getAnimations().length)).toBe(0);
  await link.scrollIntoViewIfNeeded();
  const y = await scrolled(page);
  await link.tap();
  await expect(sheet(page)).toHaveAccessibleName(question("uninstall"));
  await still(page);
  await sheet(page).getByRole("button", { name: "Close" }).tap();
  await expect(link).toBeFocused();
  expect(await scrolled(page)).toBe(y);
  // From an address: its group picked, its row on the screen under the answer.
  await page.goto("/credits");
  await page.goto("/#uninstall");
  await expect(sheet(page)).toHaveAccessibleName(question("uninstall"));
  await page.keyboard.press("Escape");
  const row = page.locator("#uninstall summary");
  await expect(row).toBeFocused();
  await expect(row).toBeInViewport();
});

test("the cards turn one at a time, only the one in view in reach, and what they show can be pressed", async ({ page }) => {
  await page.goto("/");
  await live(page);
  await laidOut(page);
  const kept = page.locator("#kept");
  const at = kept.locator("[data-turned]");
  const next = kept.getByRole("button", { name: "Next feature" });
  const back = kept.getByRole("button", { name: "Previous feature" });
  await next.scrollIntoViewIfNeeded();
  await expect(back).toHaveAttribute("aria-disabled", "true");
  for (const [i, name] of ["Media keys", "Discord status", "Scrobbling", "SponsorBlock", "The tray"].entries()) {
    await expect(at).toHaveText(`${i + 1} of 5 · ${name}`);
    await expect(kept.locator("[data-cards] > :not([inert])")).toHaveCount(1);
    const press = kept.locator("[data-cards] > :not([inert]) .act");
    if (name === "Discord status") {
      await press.tap();
      await expect(press).toHaveText("Show preview");
      await expect(kept.locator("[data-friends]")).toHaveAttribute("data-hidden", "");
    }
    if (name === "SponsorBlock") {
      await press.tap();
      await expect(press).toHaveText("Skipped the talking");
      await expect(press).toHaveText("Show the skip");
    }
    if (name === "The tray") {
      await press.tap();
      await expect(page.locator("#app [data-window]")).toHaveAttribute("data-minimised", "");
    } else await next.tap();
  }
  await expect(next).toHaveAttribute("aria-disabled", "true");
  await back.tap();
  await expect(at).toHaveText("4 of 5 · SponsorBlock");
});

test("turned to a desktop's width and back, each has its own page with the song it had", async ({ page }) => {
  const asked: string[] = [];
  page.on("request", (r) => asked.push(new URL(r.url()).pathname));
  const has = (name: string) => asked.some((p) => p.startsWith(`/_astro/${name}.`) && p.endsWith(".js"));
  const win = page.locator("[data-window]");
  const held = page.locator("[inert]").filter({ has: win });
  const phone = async (i: number) => {
    await expect(dock(page)).toBeVisible();
    await expect(held).toHaveCount(1);
    await expect(win.locator("[data-bar]")).toBeHidden();
    await expect(page.getByRole("radio", { name: "Player", exact: true })).toBeChecked();
    await expect(page.locator(".dock [data-bind=title]")).toHaveText(songs[i].title);
  };
  await page.goto("/");
  await live(page);
  await phone(0);
  expect([has("phone"), has("desk")]).toEqual([true, false]);
  await page.getByRole("button", { name: "Next song" }).filter({ visible: true }).tap();
  await phone(1);
  // Turned with a sheet open: it goes, and the focus isn't lost with it.
  await page.locator("#light [data-all-rows]").tap();
  await expect(sheet(page)).toBeVisible();
  await page.setViewportSize({ width: 1024, height: 768 });
  await expect(sheet(page)).toBeHidden();
  expect(await page.evaluate(() => document.activeElement !== document.body && document.activeElement!.checkVisibility())).toBe(true);
  await expect.poll(() => has("desk")).toBe(true);
  await expect(dock(page)).toBeHidden();
  await expect(held).toHaveCount(0);
  await expect(win.locator("[data-bar]")).toBeVisible();
  await expect(win.locator("[data-bar-title]")).toHaveText(songs[1].title);
  // A desktop's keys, and its answers in their place.
  await page.keyboard.press("3");
  await expect(win.locator("[data-bar-title]")).toHaveText(songs[2].title);
  const row = page.locator("#questions summary").first();
  await row.click();
  await expect(page.locator("#questions details[open]")).toHaveCount(1);
  await expect(sheet(page)).toBeHidden();
  await page.setViewportSize({ width: 390, height: 844 });
  await phone(2);
  await expect(page.locator("#questions details[open]")).toHaveCount(0);
  await row.tap();
  await expect(sheet(page)).toBeVisible();
  await page.keyboard.press("Escape");
  expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0);
});

test("turned on its side and back, the page is at the section being read, as far into it", async ({ page }) => {
  await page.goto("/");
  await live(page);
  await laidOut(page);
  const top = (part: string) => page.locator(part).evaluate((e) => e.getBoundingClientRect().top);
  const turn = async (width: number, height: number) => {
    await page.setViewportSize({ width, height });
    await expect.poll(() => page.evaluate(() => innerWidth)).toBe(width);
    await page.waitForTimeout(400);
  };
  for (const part of ["#light", "#lyrics", "#yours", "#questions"]) {
    // Its top a little down the screen, and there it stays.
    await page.locator(part).evaluate((e) => scrollBy({ top: e.getBoundingClientRect().top - 60, behavior: "instant" }));
    await page.waitForTimeout(300);
    expect(Math.abs((await top(part)) - 60)).toBeLessThan(2);
    for (const [width, height] of [[844, 390], [390, 844]]) {
      await turn(width, height);
      expect(Math.abs((await top(part)) - 60), `${part} at ${width}x${height}`).toBeLessThan(4);
    }
  }
  // In the middle of a long one: as much of it above.
  const above = () => page.locator("#lyrics").evaluate((e) => -e.getBoundingClientRect().top / e.offsetHeight);
  await page.locator("#lyrics").evaluate((e) => scrollBy({ top: e.getBoundingClientRect().top + e.offsetHeight / 2, behavior: "instant" }));
  await page.waitForTimeout(300);
  await turn(844, 390);
  expect(await above()).toBeCloseTo(0.5, 1);
  await turn(390, 844);
  expect(await above()).toBeCloseTo(0.5, 1);
});

test("a desktop made as narrow as a phone gets a phone's script then, and its controls work", async ({ page }) => {
  const asked: string[] = [];
  page.on("request", (r) => asked.push(new URL(r.url()).pathname));
  const has = (name: string) => asked.some((p) => p.startsWith(`/_astro/${name}.`) && p.endsWith(".js"));
  await page.setViewportSize({ width: 1024, height: 768 });
  await page.goto("/");
  await live(page);
  await expect.poll(() => has("desk")).toBe(true);
  expect(has("phone")).toBe(false);
  await page.setViewportSize({ width: 390, height: 844 });
  await expect.poll(() => has("phone")).toBe(true);
  await expect(dock(page)).toBeVisible();
  await page.locator("[data-detail=folders]").tap();
  await expect(sheet(page)).toHaveAccessibleName("What’s in the folders");
  await page.keyboard.press("Escape");
  await page.locator("#after-app label").filter({ has: page.getByRole("radio", { name: "Tray", exact: true }) }).tap();
  await expect(page.locator("#app [data-window]")).toHaveAttribute("data-minimised", "");
});

test("at 320 px, with text twice its size and on its side, nothing below the opening is cut off or runs wide", async ({ page }) => {
  for (const [width, height, size] of [[320, 568, 100], [390, 844, 200], [680, 374, 100]] as const) {
    await page.setViewportSize({ width, height });
    await page.goto("/");
    await page.evaluate((s) => (document.documentElement.style.fontSize = `${s}%`), size);
    await laidOut(page);
    await page.waitForTimeout(300);
    const cut = await page.evaluate(() => {
      const wide = document.documentElement.scrollWidth - innerWidth;
      const words = [...document.querySelectorAll<HTMLElement>("main > section:not([data-opening]) :is(h2, h3, p, summary, button, a, label), footer :is(h2, p, button, a)")]
        // (Not what is on a row that scrolls by itself.)
        .filter((e) => {
          for (let p = e.parentElement; p; p = p.parentElement) if (p.scrollWidth > p.clientWidth + 1 && /auto|scroll/.test(getComputedStyle(p).overflowX)) return false;
          return e.checkVisibility() && !e.closest("[inert], [data-replica], .visually-hidden, .penned");
        })
        .filter((e) => {
          const b = e.getBoundingClientRect();
          return b.width > 2 && (b.left < -1 || b.right > innerWidth + 1 || (e.scrollWidth > e.clientWidth + 2 && getComputedStyle(e).overflowX === "hidden"));
        })
        .map((e) => e.textContent!.trim().slice(0, 40));
      return { wide, words };
    });
    expect(cut, `${width}x${height} at ${size}%`).toEqual({ wide: 0, words: [] });
  }
});

test.describe("with reduced motion", () => {
  test.use({ reducedMotion: "reduce" });
  test("the sheet, the cards and a line are there at once", async ({ page }) => {
    await page.goto("/");
    await laidOut(page);
    await page.locator("[data-detail=folders]").tap();
    await expect(sheet(page)).toBeVisible();
    expect(await sheet(page).evaluate((e) => e.getAnimations().length)).toBe(0);
    await page.keyboard.press("Escape");
    const next = page.getByRole("button", { name: "Next feature" });
    await next.scrollIntoViewIfNeeded();
    const strip = page.locator("[data-cards]");
    await next.tap();
    expect(await strip.evaluate((e) => e.scrollLeft)).toBeGreaterThan(200);
  });
});

test.describe("without script", () => {
  test.use({ javaScriptEnabled: false });
  test("everything is there to read, answers open, and no control is there that would do nothing", async ({ page }) => {
    await page.goto("/");
    const below = page.locator("main > section:not([data-opening]), footer");
    for (const name of ["On your desktop.", "Light, and it shows", "What featherplay leaves out", "Lyrics, up close", "Make it yours", "Everything you’d miss, kept", "Questions", "For your computer."])
      await expect(page.getByRole("heading", { level: 2, name, exact: true })).toBeVisible();
    const dead = below.locator(":is(button, input):not([inert], [inert] *)").filter({ visible: true });
    await expect(dead).toHaveCount(0);
    await expect(sheet(page)).toBeHidden();
    // Every question, and its answer where it is.
    const rows = page.locator("#questions summary");
    await expect(rows.filter({ visible: true })).toHaveCount(faqGroups.flatMap((g) => g.items).length);
    await rows.nth(5).tap();
    await expect(page.locator("#questions details[open] .answer")).toBeVisible();
    // The files themselves, with no button to pass them on.
    await expect(page.locator("#download [data-release-link]").first()).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBe(0);
  });
});

test("the lists that open in place ease both ways, and turn round when pressed midway", async ({ page }) => {
  await page.goto("/");
  await live(page);
  await laidOut(page);
  for (const [press, words] of [["[data-fold] >> nth=0", ".fold > p >> nth=0"], [".foot-links button >> nth=0", ".fgroup ul >> nth=0"]]) {
    const button = page.locator(press);
    const body = page.locator(words);
    await expect(body).toBeHidden();
    // Stopped part-way by the test, so a slow machine can't miss it.
    const part = (ms: number) =>
      button.evaluate((b, ms) => {
        const el = b.closest(".fgroup, .fold")!.lastElementChild!;
        (b as HTMLElement).click();
        for (const a of el.getAnimations()) (a.pause(), (a.currentTime = ms));
        return el.getBoundingClientRect().height;
      }, ms);
    const opening = await part(60);
    expect(opening).toBeGreaterThan(4);
    // Back from there, not from the full height.
    const back = await part(0);
    expect(Math.abs(back - opening)).toBeLessThan(1);
    await expect(button).toHaveAttribute("aria-expanded", "false");
    await body.evaluate((el) => el.getAnimations().forEach((a) => a.finish()));
    await expect(body).toBeHidden();
    await button.click();
    await expect(body).toBeVisible();
    await expect.poll(() => body.evaluate((el) => el.getAnimations().length)).toBe(0);
    expect(await body.evaluate((el) => el.getBoundingClientRect().height)).toBeGreaterThan(opening);
  }
});

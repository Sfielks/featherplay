// The page theme: auto (the system's setting, dark when it has none), or the visitor's own choice,
// kept in localStorage["fp-theme"]. boot.js sets `data-theme`, and `data-choice` where there is one,
// before the first paint with the same rules; this module keeps them right afterwards.

import { idle } from "./release";

export type Theme = "dark" | "light";

const KEY = "fp-theme";
const light = matchMedia("(prefers-color-scheme: light)");
export const GROUND: Record<Theme, string> = { dark: "#0F0F0F", light: "#FFFFFF" };
/** What sits a switch out while it is out of view (content-visibility), and what waits with its own
 *  parts of a section that is in view. */
const BLOCKS =
  "body>header,main>*,body>footer,[data-window],.yours-win,.landing,.shelf,.col,.pair,.outs,.privacy,.yours-text,.cell,.replica :is(.lyrics,.queue,.bar,.np,.titlebar),.yours-win .stage>*";
const INSTANT = "fp-theme-instant";
const QUIET = "theme-quiet";
const FADE = "theme-fade";
const root = document.documentElement;

/** The choice made on this page, for a browser that keeps none. */
let picked: Theme | undefined;
let onShow: ((block: HTMLElement) => void) | undefined;

export function onThemeShow(fn: (block: HTMLElement) => void): void {
  onShow = fn;
}

const chosen = (): Theme | undefined => {
  try {
    const v = localStorage.getItem(KEY);
    if (v === "dark" || v === "light") return v;
  } catch {}
  return picked;
};
const system = (): Theme => (light.matches ? "light" : "dark");
const wanted = (): Theme => chosen() ?? system();

export const currentTheme = (): Theme => (root.dataset.theme === "light" ? "light" : "dark");

/** Shared clock for the running theme fade, read by the 3D scene without forcing a style recalc. */
export const fadeClock = { start: 0, ms: 0, done: null as Promise<unknown> | null };

function apply(theme: Theme) {
  const changed = root.dataset.theme !== theme;
  fadeClock.ms = 0;
  fadeClock.done = null;
  root.dataset.theme = theme;
  document.querySelector('meta[name="theme-color"]')?.setAttribute("content", GROUND[theme]);
  if (changed) dispatchEvent(new CustomEvent<Theme>("themechange", { detail: theme }));
}

const held = new Set<HTMLElement>();
let switching = 0;
let prepTimer = 0;
let prepBlocks: HTMLElement[] = [];
let prepClip: [HTMLElement, string][] = [];
const reduced = matchMedia("(prefers-reduced-motion: reduce)");
const cs = getComputedStyle;
const q = <T extends Element = HTMLElement>(s: string) => [...document.querySelectorAll<T>(s)];

const off = (el: Element, r = el.getBoundingClientRect(), near = 0) =>
  el.tagName !== "HEADER" && r.height && (r.bottom <= -near || r.top >= innerHeight + near);

/** Its size without its borders and as laid out (not as a transform draws it): the room it keeps. */
function size(b: HTMLElement, r: DOMRect): string {
  const s = cs(b);
  const plain = s.transform === "none";
  const px = parseFloat;
  return `${(plain ? r.width : px(s.width)) - px(s.borderLeftWidth) - px(s.borderRightWidth)}px ${(plain ? r.height : px(s.height)) - px(s.borderTopWidth) - px(s.borderBottomWidth)}px`;
}

const show = (b: HTMLElement) => {
  b.style.contentVisibility = b.style.containIntrinsicSize = b.style.padding = "";
  held.delete(b);
};

const reveal = (b: HTMLElement, id: number, after?: () => void) => {
  show(b);
  requestAnimationFrame(() => {
    if (id !== switching) return;
    onShow?.(b);
    b.classList.remove(QUIET);
    after && requestAnimationFrame(() => id === switching && after());
  });
};

/** Scrolled on before they were all back: the ones within a screen of the view, at once. */
function wake() {
  for (const b of held) if (!off(b, undefined, innerHeight)) reveal(b, switching);
  if (!held.size) removeEventListener("scroll", wake);
}

function measureAndQuiet(): { blocks: HTMLElement[]; clip: [HTMLElement, string][] } {
  const win = document.querySelector<HTMLElement>("[data-window]");
  // When window-fade.ts has cloned a still, the window sits the fade out: leave its subtree alone.
  const stilled = !!win && win.children.length > 1;
  const blocks = q(BLOCKS).filter((b) => !(stilled && b !== win && win.contains(b)));
  // Without containment the contents still set the height. Removing padding would move the page.
  const canHide = CSS.supports("content-visibility", "hidden");
  const away: HTMLElement[] = [];
  const inAway = (el: Element) => away.some((p) => p.contains(el));
  const boxes = (canHide ? blocks : []).map((b) => {
    if (inAway(b)) return "";
    const r = b.getBoundingClientRect();
    if (!off(b, r)) return "";
    away.push(b);
    return held.has(b) ? "" : size(b, r);
  });
  // Lyric lines clipped outside their scroll box sit the fade out too, keeping their exact unscaled size.
  const pad = root.dataset.playing === "true" ? 80 : 0;
  const clip: [HTMLElement, string][] = [];
  const unclip: HTMLElement[] = [];
  for (const box of canHide ? q(".lyrics,.lc-view") : []) {
    if (inAway(box) || (stilled && win.contains(box))) continue;
    const cr = box.getBoundingClientRect();
    const top = Math.max(0, cr.top) - pad;
    const bot = Math.min(innerHeight, cr.bottom) + pad;
    if (bot <= top) continue;
    for (const li of box.querySelectorAll<HTMLElement>("li")) {
      const r = li.getBoundingClientRect();
      if (r.height && (r.bottom <= top || r.top >= bot)) {
        const s = cs(li);
        // (Without its padding, which it keeps: any wider and the lines in view would break elsewhere.)
        const px = parseFloat;
        clip.push([li, held.has(li) ? "" : `${px(s.width) - px(s.paddingLeft) - px(s.paddingRight)}px ${px(s.height) - px(s.paddingTop) - px(s.paddingBottom)}px`]);
      } else if (held.has(li)) unclip.push(li);
    }
  }
  const sprite = document.querySelector<HTMLElement>(".sec-leaves .sprite");
  if (sprite) {
    if (away.some((b) => b.classList.contains("pair"))) clip.push([sprite, ""]);
    else if (held.has(sprite)) unclip.push(sprite);
  }
  blocks.forEach((b, i) => {
    if (boxes[i]) {
      b.style.containIntrinsicSize = boxes[i];
      b.style.padding = "0";
      b.style.contentVisibility = "hidden";
      held.add(b);
    } else if (held.has(b) && !away.includes(b)) show(b);
    b.classList.add(QUIET);
  });
  for (const el of unclip) show(el);
  for (const [el, sz] of clip) {
    if (sz) el.style.containIntrinsicSize = sz;
    el.style.contentVisibility = "hidden";
    held.add(el);
  }
  return { blocks, clip };
}

function unbindPrep() {
  clearTimeout(prepTimer);
  prepTimer = 0;
  removeEventListener("scroll", clearPrep);
  removeEventListener("pointercancel", clearPrep);
  removeEventListener("pointerup", onPrepUp);
}

function clearPrep() {
  if (!prepTimer) return;
  unbindPrep();
  for (const el of [...held]) show(el);
  for (const b of prepBlocks) b.classList.remove(QUIET);
  prepBlocks = [];
  prepClip = [];
}

function onPrepUp(e: Event) {
  if (!(e.target as Element).closest?.("[data-theme-toggle]")) clearPrep();
}

/** Hide offscreen blocks and quiet hover transitions as the toggle goes down so click starts faster. */
function prepareFade(event: Event) {
  if (
    prepTimer ||
    reduced.matches ||
    root.classList.contains(FADE) ||
    !(event.target as Element).closest?.("[data-theme-toggle]")
  ) return;
  try {
    if (sessionStorage.getItem(INSTANT) === "1") return;
  } catch {}
  const p = measureAndQuiet();
  prepBlocks = p.blocks;
  prepClip = p.clip;
  prepTimer = window.setTimeout(clearPrep, 1000);
  addEventListener("scroll", clearPrep, { passive: true });
  addEventListener("pointercancel", clearPrep);
  addEventListener("pointerup", onPrepUp);
}

function switchTo(theme: Theme) {
  // To or from auto, the colours can stay as they are: put back what the press prepared.
  if (root.dataset.theme === theme) return clearPrep();
  const id = ++switching;
  removeEventListener("scroll", wake);
  let blocks: HTMLElement[];
  let clip: [HTMLElement, string][];
  if (prepTimer) {
    unbindPrep();
    blocks = prepBlocks;
    clip = prepClip;
    prepBlocks = [];
    prepClip = [];
  } else {
    ({ blocks, clip } = measureAndQuiet());
  }
  let fast = false;
  try {
    fast = sessionStorage.getItem(INSTANT) === "1";
  } catch {}
  root.classList.add(FADE);
  if (fast) root.classList.add(QUIET);
  apply(theme);

  const running = fast ? [] : (cs(root).color, root.getAnimations().filter((a) => a instanceof CSSTransition));
  // Lock every theme animation (root tokens, toggle icons, window still, desk) to one start time
  // one frame back so the very first painted frame already shows change and nothing lags behind.
  const paired = running.length
    ? document.getAnimations().filter((a) => {
        const t = (a.effect as KeyframeEffect | null)?.target;
        return (
          (a instanceof CSSTransition && t instanceof Element && !!t.closest("[data-theme-toggle]")) ||
          (a instanceof CSSAnimation && /^(win-(still|new)|desk-(in|out))$/.test(a.animationName))
        );
      })
    : [];
  const all = [...running, ...paired];
  const now = document.timeline?.currentTime;
  if (running.length && typeof now === "number") {
    const start = now - 4;
    // Read all states before writing startTime so Blink doesn't flush style on every iteration.
    const pending = all.filter((a) => a.playState === "running" && a.startTime === null);
    for (const a of pending) a.startTime = start;
  }
  const settled = running.length ? Promise.allSettled(running.map((a) => a.finished)) : null;
  fadeClock.start =
    running.length && typeof running[0].startTime === "number"
      ? running[0].startTime
      : typeof now === "number"
        ? now - 4
        : 0;
  fadeClock.ms = running.length ? Number(running[0].effect?.getComputedTiming().duration) || 0 : 0;
  fadeClock.done = settled;
  let done = !running.length;
  const frame = (fn: (now: number) => void) => requestAnimationFrame((now) => id === switching && fn(now));
  if (!done) {
    let last = 0, frames = 0, long = 0;
    const remember = () => {
      try {
        sessionStorage.setItem(INSTANT, "1");
      } catch {}
    };
    const tick = (now: number) => {
      // (Before `done`: a frame longer than the whole fade ends it too, and the slowest device of all
      // would go on trying it.)
      if (last) {
        const gap = now - last;
        frames++;
        long = gap > 34 ? long + 1 : 0;
        if ((frames === 1 && gap > 51) || long >= 2) {
          for (const a of all) a.finish();
          // Cut a stalled first frame short, but only two late frames in a row cost the tab its fades.
          if (long >= 2) remember();
          else frame((next) => next - now > 34 && remember());
          return;
        }
      }
      if (done) return;
      last = now;
      frame(tick);
    };
    frame(tick);
  }
  (settled ?? Promise.resolve()).then(() => {
    if (id !== switching) return;
    done = true;
    frame(() => {
      root.classList.remove(FADE, QUIET);
      for (const [el] of clip) show(el);
      frame(() => {
        for (const b of blocks) if (!held.has(b)) b.classList.remove(QUIET);
        if (!held.size) return;
        addEventListener("scroll", wake, { passive: true });
        const next = () => {
          if (id !== switching) return;
          const b = held.values().next().value;
          if (!b) return removeEventListener("scroll", wake);
          reveal(b, id, () => idle(next));
        };
        idle(next);
      });
    });
  });
}

/** The visitor's choice; without one, auto again. */
export function setTheme(theme?: Theme): void {
  picked = theme;
  try {
    if (theme) localStorage.setItem(KEY, theme);
    else localStorage.removeItem(KEY);
  } catch {}
  switchTo(wanted());
  labelToggles();
}
const flip = (theme: Theme): Theme => (theme === "dark" ? "light" : "dark");
export const otherTheme = (): Theme => flip(currentTheme());
/** What a press of the button gives. From auto, the theme that isn't showing: every first press is seen. */
const nextChoice = (): Theme | undefined => {
  const now = chosen();
  return !now ? flip(system()) : now === system() ? undefined : system();
};

const toggles = () => q<HTMLButtonElement>("[data-theme-toggle]");
function labelToggles() {
  const now = chosen();
  if (now) root.dataset.choice = now;
  else delete root.dataset.choice;
  for (const b of toggles()) b.setAttribute("aria-label", `Theme: ${now ?? "auto"}. Switch to ${nextChoice() ?? "auto"}`);
}

let started: boolean;

/** Follows the system on auto, and wires every `[data-theme-toggle]`. */
export function initTheme(): void {
  if (started) return;
  started = true;
  apply(wanted());
  light.addEventListener("change", () => {
    switchTo(wanted());
    labelToggles();
  });
  addEventListener("pointerdown", prepareFade);
  for (const b of toggles()) b.addEventListener("click", () => setTheme(nextChoice()));
  labelToggles();
}

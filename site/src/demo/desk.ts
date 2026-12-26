// The desk's colour (Desk.astro): the playing song's tones for the theme in use, faded in on the
// slot underneath by opacity (900 ms for a new song, the theme's own clock for a theme switch),
// then the slots swap roles. Nothing animates inside the masked layers. Under reduced motion the
// tones change at once.

import type { Player, Theme } from "./player";

const SONG_MS = 900;

export function bindDesk(desk: HTMLElement, player: Player): void {
  const slots = [...desk.querySelectorAll<HTMLElement>("[data-slot]")];
  if (slots.length !== 2) return;
  const tones = JSON.parse(desk.dataset.tonesMap ?? "{}") as Record<string, string>;
  const root = document.documentElement;
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  const theme = (): Theme => (root.dataset.theme === "light" ? "light" : "dark");
  let front = 0;
  let timer = 0;
  let theming = false;
  let colour = "";

  const paint = (slot: HTMLElement, hex: string, t: Theme) => {
    const key = `${t}:${hex}`;
    slot.style.cssText = tones[key] ?? "";
    slot.dataset.tones = t;
    slot.dataset.key = key;
  };
  /** True when the opening's opaque WebGL canvas covers the whole viewport over the desk. */
  const covered = () =>
    root.hasAttribute("data-journey") &&
    !document.querySelector(".journey[data-away]") &&
    !!document.querySelector(".journey .view:not(.ends) > canvas.drawn");
  const uncover = () => delete desk.dataset.covered;
  // A change while a fade runs waits for it to end, then fades on from there: cutting it short
  // repainted the slot that was showing with the new tones at once (a jump in one frame).
  let next: { hex: string; ms: number } | null = null;
  const resume = () => {
    if (!next) return;
    const n = next;
    next = null;
    requestAnimationFrame(() => requestAnimationFrame(() => set(n.hex, n.ms)));
  };
  const finish = () => {
    if (!timer) return;
    clearTimeout(timer);
    timer = 0;
    const back = slots[1 - front];
    back.classList.add("front");
    back.classList.remove("fading", "in");
    slots[front].classList.remove("front");
    front = 1 - front;
    // (A frame later: the slot that was showing has gone out of sight by then, with no fade,
    // so the next fade starts from nothing.)
    resume();
  };
  const set = (hex: string, ms: number) => {
    const t = theme();
    const key = `${t}:${hex}`;
    if (timer || theming) {
      // Already fading to these tones: let the fade run; else the next waits for it.
      next = slots[1 - front].dataset.key === key ? null : { hex, ms };
      return;
    }
    const f = slots[front];
    if (f.dataset.key === key) return;
    if (reduced.matches || ms <= 0 || !f.dataset.key) {
      paint(f, hex, t);
      paint(slots[1 - front], hex, t);
      return;
    }
    const back = slots[1 - front];
    back.classList.remove("ready");
    paint(back, hex, t);
    back.style.setProperty("--fade", `${ms}ms`);
    back.classList.add("fading");
    // Two frames to paint the new tones while still out of sight, then the fade.
    requestAnimationFrame(() => requestAnimationFrame(() => back.classList.contains("fading") && back.classList.add("in")));
    timer = window.setTimeout(finish, ms + 100);
  };

  // Pre-paint the opposite theme as the button goes down so the theme fade starts with zero paint cost.
  const prepare = (event: Event) => {
    if (
      !colour ||
      timer ||
      theming ||
      reduced.matches ||
      root.classList.contains("theme-quiet") ||
      covered() ||
      !(event.target as Element).closest?.("[data-theme-toggle]") ||
      (event instanceof KeyboardEvent && event.key !== "Enter" && event.key !== " ")
    ) return;
    const back = slots[1 - front];
    const other: Theme = theme() === "dark" ? "light" : "dark";
    if (back.dataset.key !== `${other}:${colour}`) paint(back, colour, other);
    back.classList.add("ready");
    back.onanimationend = (e) => {
      if (e.target === back && e.animationName === "desk-wait") back.classList.remove("ready");
    };
  };
  for (const type of ["pointerdown", "keydown"]) addEventListener(type, prepare, true);

  const switchTheme = () => {
    if (!colour) return;
    const t = theme();
    const key = `${t}:${colour}`;
    const f = slots[front];
    const back = slots[1 - front];
    if (timer) {
      clearTimeout(timer);
      timer = 0;
      back.classList.remove("fading", "in");
    }
    back.classList.remove("ready");
    const hidden = covered();
    if (reduced.matches || root.classList.contains("theme-quiet") || !f.dataset.key || hidden) {
      theming = false;
      back.classList.remove("fading", "theme", "theme-out");
      back.style.removeProperty("--from");
      paint(f, colour, t);
      paint(back, colour, t);
      if (hidden) {
        desk.dataset.covered = "";
        addEventListener("scroll", uncover, { once: true, passive: true });
      }
      return;
    }
    uncover();
    if (!theming && f.dataset.key === key) return;
    const op = theming ? getComputedStyle(back).opacity : "";
    const backOut = theming && f.dataset.key === key;
    if (!backOut && back.dataset.key !== key) paint(back, colour, t);
    back.classList.remove("fading", "theme", "theme-out");
    if (op) back.style.setProperty("--from", op);
    else back.style.removeProperty("--from");
    theming = true;
    back.onanimationend = (e) => {
      if (e.target !== back || !/^desk-(in|out)$/.test(e.animationName)) return;
      theming = false;
      back.classList.remove("fading", "theme", "theme-out");
      back.style.removeProperty("--from");
      if (e.animationName === "desk-in") {
        back.classList.add("front");
        slots[front].classList.remove("front");
        front = 1 - front;
      }
      resume();
    };
    back.classList.add("fading", backOut ? "theme-out" : "theme");
  };

  player.subscribe((s) => {
    if (!s.song || s.song.colour === colour) return;
    const firstTime = !colour;
    colour = s.song.colour;
    set(colour, firstTime ? 0 : SONG_MS);
  });
  addEventListener("themechange", switchTheme);
  addEventListener("transitionend", ({ target }) => target === root && uncover());
}

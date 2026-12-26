// The desktop demo (Stage.astro), composed by measure: the words read where the headline set
// itself, src/scripts/first-math.ts decides the arrangement and the sizes, and this places the
// words, the shelf and the window's room (the two notes: first-notes.ts). Measured on load, when the fonts arrive
// and on resize, never per frame. Phones and small rooms stack by CSS alone (data-laid="stack").
// The demo stays hidden until its window is in place.

import { compose, type Plan } from "./first-math";
import { whenWindow } from "../demo/window";
import { firstPlaced } from "../demo/lines";

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** Marks the sleeves at each row's ends, where their titles open inward (Shelf.astro). */
function edges(shelf: HTMLElement | null): void {
  if (!shelf) return;
  const cols = Number(shelf.style.getPropertyValue("--cols")) || shelf.childElementCount;
  [...shelf.children].forEach((el, i) => {
    const edge = i % cols === 0 ? "l" : i % cols === cols - 1 ? "r" : null;
    if (edge) el.setAttribute("data-edge", edge);
    else el.removeAttribute("data-edge");
  });
}

let plan: Plan | null = null;
const placed: ((plan: Plan | null) => void)[] = [];
/** Each time the first screen has been laid out and its window placed (and now, if it has). */
export function onFirst(fn: (plan: Plan | null) => void): void {
  placed.push(fn);
  if (document.querySelector("[data-first][data-shown]")) fn(plan);
}

export function startFirst(): void {
  const stage = document.querySelector<HTMLElement>("[data-stage]");
  const first = stage?.querySelector<HTMLElement>("[data-first]");
  if (!stage || !first) return;
  const root = document.documentElement;
  const head = first.querySelector<HTMLElement>("[data-head]")!;
  const lines = [...head.querySelectorAll<HTMLElement>(".line")];
  const col = first.querySelector<HTMLElement>("[data-col]")!;
  const shelf = first.querySelector<HTMLElement>("[data-shelf]");
  const slot = first.querySelector<HTMLElement>("[data-win-slot]")!;

  const px = (n: number) => `${Math.round(n * 100) / 100}px`;
  function measure() {
    const vw = root.clientWidth;
    const vh = innerHeight;
    // The column's width, then its height at that width.
    const colW = 340;
    first.style.setProperty("--col-w", px(colW));
    const fs = parseFloat(getComputedStyle(head).fontSize);
    const lh = parseFloat(getComputedStyle(head).lineHeight) || fs * 0.94;
    const colGap = Math.round(clamp(fs * 0.34, 18, 32));
    const p = (plan = compose(vw, vh, { l1w: lines[0].offsetWidth, l2w: lines[1].offsetWidth, lh, colW, colH: col.offsetHeight, colGap }, shelf?.childElementCount));
    if (!p) {
      first.dataset.laid = "stack";
      for (const k of ["--hx", "--hy", "--cy", "--first-h", "--col-w"]) first.style.removeProperty(k);
      // The shelf's place and size in the composition go with it: stacked, its CSS sizes it.
      for (const k of ["--sx", "--sy", "--sz", "--sg"]) shelf?.style.removeProperty(k);
      if (shelf) shelf.style.setProperty("--cols", shelf.dataset.cols ?? "3");
      edges(shelf);
      delete slot.dataset.fitW;
      slot.dataset.fit = "first";
      slot.removeAttribute("style");
      first.dataset.fl = String(first.getBoundingClientRect().left);
      // Stacked in a room too short for it (the first screen held to one screen by the story),
      // the shelf would be pushed onto the words: it steps aside instead (its songs are in the
      // capsule's song flyout and the app's own queue too).
      if (shelf) {
        shelf.removeAttribute("data-off");
        const s = shelf.getBoundingClientRect();
        const c = col.getBoundingClientRect();
        const f = first.getBoundingClientRect();
        shelf.toggleAttribute("data-off", s.top < c.bottom + 8 || s.bottom > f.bottom + 0.5);
      }
      return;
    }
    first.dataset.laid = p.kind;
    first.dataset.fl = String(p.fl);
    first.style.setProperty("--hx", px(p.text.x));
    first.style.setProperty("--hy", px(p.text.y));
    first.style.setProperty("--cy", px(p.text.y + lh * 2 + colGap));
    first.style.setProperty("--first-h", px(Math.max(vh, p.win.y + p.win.h + 24, p.shelf.off ? 0 : p.shelf.y + p.shelf.h + 24)));
    if (shelf) {
      shelf.toggleAttribute("data-off", p.shelf.off);
      shelf.style.setProperty("--sx", px(p.shelf.x));
      shelf.style.setProperty("--sy", px(p.shelf.y));
      shelf.style.setProperty("--sz", `${Math.floor(p.shelf.size)}px`);
      shelf.style.setProperty("--sg", `${p.shelf.gap}px`);
      shelf.style.setProperty("--cols", String(p.shelf.cols));
      edges(shelf);
    }
    // The window's room is exactly the window: window.ts draws the app at the size decided here.
    Object.assign(slot.style, { left: px(p.win.x), top: px(p.win.y), width: px(p.win.w), height: px(p.win.h) });
    slot.dataset.fitW = String(p.fit.w);
    slot.dataset.fitH = String(p.fit.h);
    delete slot.dataset.fit;
  }

  // ---- On load, fonts and resize ----
  let frame = 0;
  const relayout = () => {
    if (frame) return;
    frame = requestAnimationFrame(async () => {
      frame = 0;
      measure();
      const win = await whenWindow;
      win.layout();
      if (first.hasAttribute("data-shown")) placed.forEach((fn) => fn(plan));
    });
  };
  // At load, not while the scripts start (a measure would force the page's first layout inside
  // their task): the composition on the first frame, the window placed in it on the next, and
  // only then the lines and the lyrics (src/demo/lines.ts), each its own task, not one long
  // one. The first screen is hidden until it is placed.
  frame = requestAnimationFrame(() => {
    frame = 0;
    measure();
    requestAnimationFrame(async () => {
      const win = await whenWindow;
      win.layout();
      first.toggleAttribute("data-shown", true);
      placed.forEach((fn) => fn(plan));
      firstPlaced();
    });
  });
  document.fonts?.ready.then(relayout);
  addEventListener("resize", relayout);
}

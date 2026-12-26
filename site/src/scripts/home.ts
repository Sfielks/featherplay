// The home page's own script, all of it: one file, in the order of the page. (A script in each
// component would be a file for each, and a request.)
import { bindPieces } from "../demo/bind-pieces";
import { bindCustomise } from "../demo/customise";
import { bindDesk } from "../demo/desk";
import { bindLyricOptions } from "../demo/lyric-options";
import { bindReplicas } from "../demo/replica";
import { bindWindow } from "../demo/window";
import { startBar } from "./bar";
import { startClock } from "./clock";
import { bindFaq } from "./faq";
import { startFirst } from "./first";
import { fitYours } from "./fit";
import { bindJourney } from "./journey";
import { bindLeavesOut } from "./leaves-out";
import { lightDesk } from "./light";
import { keepPlace } from "./place";
import { bindNotes } from "./notes";
import { bindNumbers } from "./numbers";
import { initSegmented } from "./segmented";

const root = document.documentElement;
// The page is made ready for its script before the first paint (boot.js). Where that couldn't come it stays the
// page without script: its players would have no controls to show.
if (!root.classList.contains("js")) throw new Error("boot.js is missing: the page stays without its players");
const $ = (selector: string) => document.querySelector<HTMLElement>(selector);

// Below-the-fold sections wait to be laid out on a fresh load at the top (release.ts). Defer
// their bindings until their section releases, comes near the viewport, or receives input, so
// first paint and early frames stay free of off-screen DOM work while hash loads, reloads,
// anchor jumps, and immediate clicks or key presses bind at once.
const split = root.classList.contains("split");
const waiting = new Map<Element, () => void>();
let registered = false;
const wakeEvents = ["click", "focusin", "keydown"] as const;
const flushWaiting = (match: (el: Element) => boolean) => {
  for (const [el, fn] of [...waiting]) {
    if (!match(el)) continue;
    waiting.delete(el);
    try { fn(); } catch (err) { reportError(err); }
  }
  if (registered && !waiting.size) {
    document.removeEventListener("released", onReleased);
    for (const ev of wakeEvents) document.removeEventListener(ev, onWake, true);
  }
};
const onReleased = (e: Event) => {
  const t = (e as CustomEvent<Element>).detail;
  flushWaiting((el) => el === t || t.contains(el));
};
const onWake = (e: Event) => e.target instanceof Node && flushWaiting((el) => el.contains(e.target as Node));
if (split) {
  document.addEventListener("released", onReleased);
  for (const ev of wakeEvents) document.addEventListener(ev, onWake, true);
}
const onSection = (sel: string, fn: () => void) => {
  const el = $(sel);
  if (!el) return;
  if (!split || el.hasAttribute("data-released")) fn();
  else waiting.set(el, fn);
};

// What only a desktop needs comes on its own, asked for at once there, or when the page first gets as
// wide (a phone turned, a window made wider). boot.js keeps the story's room until it's here.
const wide = matchMedia("(width >= 761px)");
const early = wide.matches ? import("./desk") : null;
root.toggleAttribute("data-starting", !!early);
const startDesk = async (script: Promise<typeof import("./desk")>) => {
  try {
    (await script).startDesk(player!);
  } catch (e) {
    reportError(e);
  }
  root.removeAttribute("data-starting");
  dispatchEvent(new Event("started"));
};

// WebKit runs this without waiting for a style sheet that comes late, and what follows measures the
// page: without phone.css a phone has no room for the opening's pinned stage.
await Promise.all(
  [...document.querySelectorAll<HTMLLinkElement>('link[rel="stylesheet"]')]
    .filter((link) => !link.sheet && matchMedia(link.media).matches)
    .map((link) => new Promise((done) => (link.onload = link.onerror = done))),
);

const player = bindReplicas();
const parts = [
  () => {
    startBar(player);
    const desk = $("[data-desk]");
    if (desk && player) bindDesk(desk, player);
    lightDesk(desk);
  },
  () => {
    const el = $("[data-window]");
    if (player && el) bindWindow(el, player);
  },
  keepPlace,
  initSegmented,
  bindNotes,
  () => {
    if (!player) return;
    bindPieces(player);
    bindJourney(player);
    startFirst();
  },
  () => {
    if (early || wide.matches) startDesk(early ?? import("./desk"));
    else wide.addEventListener("change", () => startDesk(import("./desk")), { once: true });
  },
  () => {
    // Sections out of view are marked so that a song's colour change fades only where it is seen
    // (system.css section[data-away]).
    const io = new IntersectionObserver(
      (es) => {
        for (const e of es) {
          e.target.toggleAttribute("data-away", !e.isIntersecting);
          if (e.isIntersecting && waiting.size) flushWaiting((el) => el === e.target);
        }
      },
      { rootMargin: "64px" },
    );
    for (const s of document.querySelectorAll("main > section")) io.observe(s);
    for (const el of document.querySelectorAll<HTMLElement>("[data-clock]")) startClock(el);
  },
  () => onSection("#light", bindNumbers),
  () => onSection("#leaves", bindLeavesOut),
  () =>
    onSection("#lyrics", () => {
      const lyrics = $("#lyrics");
      if (lyrics && player) bindLyricOptions(lyrics, player);
    }),
  () =>
    onSection("#yours", () => {
      const yours = $("[data-yours]");
      if (yours && player) bindCustomise(yours, player);
      fitYours();
    }),
  () =>
    onSection("#questions", () => {
      const faq = $("[data-faq]");
      if (faq) bindFaq(faq);
    }),
];
// Each by itself: one that fails says so and leaves the others, and the browser can paint and
// answer between two of them (where it has no `scheduler.yield`, Safari, they are one step).
for (const start of parts) {
  try {
    start();
  } catch (e) {
    reportError(e);
  }
  await (window as unknown as { scheduler?: { yield?(): Promise<void> } }).scheduler?.yield?.();
}
registered = true;
if (split && !waiting.size) {
  document.removeEventListener("released", onReleased);
  for (const ev of wakeEvents) document.removeEventListener(ev, onWake, true);
}

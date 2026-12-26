// The pinned app moves from the first screen to whole, narrow and in the tray.
// Each move plays in its own time. The live controls change layout once,
// in the middle of a resize (story-morph.ts).

import type { Player } from "../demo/player";
import { whenWindow } from "../demo/window";
import { fitWindow, IDEAL } from "../demo/fit";
import { LYRICS_MIN } from "./first-math";
import { LEN, RESTS, captionOpacity, phases, pictureAt, seg, storyClock, wordsGone } from "./story-math";
import { hideNote, showNoteAt } from "./notes";
import { sceneWheel } from "./smooth";
import { morpher } from "./story-morph";

export const STORY = "(min-width: 761px) and (min-height: 600px) and (prefers-reduced-motion: no-preference)";
/** The narrow window, in the app's px: its real least width, and a phone-like height. */
const NARROW = { w: 480, h: 660 };
/** The capsule's foot: the story's pictures stay below it. */
const CAP_B = 60;

type Rect = { x: number; y: number; w: number; h: number };
const lerp = (a: number, b: number, t: number) => a + (b - a) * t;

export async function startStory(player: Player): Promise<void> {
  const root = document.documentElement;
  const mq = matchMedia(STORY);
  const stage = document.querySelector<HTMLElement>("[data-stage]");
  const pin = stage?.querySelector<HTMLElement>("[data-pin]");
  if (!stage || !pin) return;
  // The story's script is here: the pinned stage boot.js promised is kept.
  root.toggleAttribute("data-story-live", true);
  const win = await whenWindow;
  const hero = [...stage.querySelectorAll<HTMLElement>(".first > .head, .first > .col, .first > [data-shelf], .first > .hand")];
  // The notes only fade: their place is their translate (src/scripts/notes.ts showNoteAt).
  const hand = (el: HTMLElement) => el.classList.contains("hand");
  const caps = [...stage.querySelectorAll<HTMLElement>("[data-cap]")];
  const morph = morpher(win);
  const songFly = document.getElementById("fly-song");
  const stillNote = stage.querySelector<HTMLElement>("[data-note='playing']");
  const steps = document.querySelector<HTMLElement>("[data-steps]");
  /** The story's flyout goes when its beat ends, or the story does. */
  const endBeat = () => {
    if (stillNote) hideNote(stillNote);
    if (!songFly?.hasAttribute("data-story")) return;
    delete songFly.dataset.story;
    if (!songFly.matches(":popover-open")) return;
    // Back into the capsule's song it came out of (Bar.astro: data-into), which takes it.
    songFly.hidePopover();
    const chip = document.querySelector<HTMLElement>("[data-site-bar] [data-np]");
    if (chip?.getClientRects().length) {
      chip.toggleAttribute("data-caught", true);
      setTimeout(() => chip.removeAttribute("data-caught"), 800);
    }
  };

  let G: {
    top: number;
    L: { w: number; h: number };
    r1: Rect & { s: number };
    r2: Rect & { s: number };
    caps: { x: number; y: number }[];
    /** Caption 3 kept clear of the tray's flyout (fitTrayWords), for this measure. */
    trayFit?: boolean;
    memory?: { x: number; y: number; scale: number };
  } | null = null;

  // The tray's hold: the song's flyout opens under the capsule's song (bar.ts), and on a narrow
  // screen it would cover the hold's words. Before they show, they are kept to the room left of
  // where the flyout will be (worked out as bar.ts places it, from the capsule as it is now).
  const siteBar = document.querySelector<HTMLElement>("[data-site-bar]");
  const np = siteBar?.querySelector<HTMLElement>("[data-np]");
  function fitTrayWords() {
    // (Only from the capsule: the flyout opens under it. A jump straight into the story can
    // come before the bar has become one; then it is done as it does, below.)
    if (!G || G.trayFit || siteBar?.dataset.state !== "capsule") return;
    G.trayFit = true;
    G.memory = undefined;
    const cap = caps[2];
    if (!np || !songFly) return;
    const vw = root.clientWidth;
    const w = Math.min(22 * 16, vw - 16);
    // Where the capsule's song rests (less the glide it may be in, as bar.ts reads it).
    const r = np.getBoundingClientRect();
    const t = getComputedStyle(np.closest("[data-part]") ?? np).translate;
    const dx = t === "none" ? 0 : parseFloat(t) || 0;
    const left = Math.max(8, Math.min(r.left - dx + r.width / 2 - w / 2, vw - w - 8));
    const room = Math.floor(left - 24 - G.caps[2].x);
    if (room >= cap.offsetWidth) return;
    cap.style.width = `${Math.max(200, room)}px`;
    G.caps[2].y = CAP_B + (innerHeight - CAP_B) / 2 - cap.offsetHeight / 2;
  }

  // As the pin releases, the chart takes over the tray's memory figure.
  // Both slots scroll at the same speed. Read their separation once, then
  // let the chart catch up without adding another pinned section.
  const head = document.querySelector<HTMLElement>("#light .sec-head")!;
  const memory = head.querySelector<HTMLElement>(".memory")!;
  const chart = document.querySelector<HTMLElement>("#light .lead-mem")!;
  /** The chart's heading over the chart, not beside it (Numbers.astro). */
  const stacked = matchMedia("(width < 1080px)");
  /** How far along the figure's way its heading shows: over the chart, once that is in sight. */
  const heads = () => (stacked.matches ? 0.75 : 0.5);
  /** How far apart the two slots are, once the pin has let go. */
  function apart() {
    if (!G!.memory) {
      head.style.transform = "";
      const a = source.getBoundingClientRect();
      const b = memory.getBoundingClientRect();
      const size = (el: HTMLElement) => parseFloat(getComputedStyle(el.firstElementChild!).fontSize);
      G!.memory = { x: a.left - b.left, y: b.top - a.top, scale: size(source) / size(memory) };
      head.style.transformOrigin = "0 " + (b.top - head.getBoundingClientRect().top) + "px";
    }
    return G!.memory;
  }
  const source = caps[2].querySelector<HTMLElement>(".memory")!;
  function carryMemory(distance: number) {
    if (!G || distance <= 0 || distance > innerHeight * 1.5) {
      if (caps[2].hasAttribute("data-passing")) {
        caps[2].removeAttribute("data-passing");
        head.removeAttribute("data-follow");
        head.style.transform = "";
        head.style.transformOrigin = "";
      }
      return;
    }
    const { x, y, scale } = apart();
    const t = seg(distance, 0, y);
    caps[2].toggleAttribute("data-passing", true);
    head.toggleAttribute("data-follow", t < heads());
    head.style.transform = t === 1 ? "" :
      `translate(${x * (1 - t)}px, ${distance - y}px) scale(${lerp(scale, 1, t)})`;
  }

  let warmed = false;
  let warmTimer = 0;
  /** Puts back what is being drawn ahead of time; null while nothing is. */
  let warming: (() => void) | null = null;
  const stopWarm = () => {
    clearTimeout(warmTimer);
    warmTimer = 0;
    warming?.();
    warming = null;
  };
  /** The visitor moves or presses: it stops, and begins again once they rest, on a machine quick enough for it.
   *  (Rest is longer than a late frame: the opening's own moves show here only as the page's scrolling.) */
  const deferWarm = () => {
    if (!warming && !warmTimer) return;
    stopWarm();
    if (pin!.dataset.warmed) warmTimer = window.setTimeout(warm, 300);
  };
  /** The first change of shape, drawn once ahead of time while the opening rests, too faint to see: a GPU builds
   *  its shaders when it first meets an effect, and the change itself stopped for some 80 ms. What the section
   *  holds is moved over the screen, never the section: links, the wheel's steps and the bar ask where that is. */
  function warm() {
    // (Called by the opening too, with a timer still out: that one would start it again in the middle of a move, or of
    // itself, where it finds the window lifted already and draws the rest where nobody sees it.)
    clearTimeout(warmTimer);
    warmTimer = 0;
    if (warmed || !G || !mq.matches || target > 0 || lastP > 0 || win.minimised || stage!.getBoundingClientRect().top < innerHeight) return;
    // The opening draws the window itself first (journey.ts), and says when: the two never hold the pin at once.
    if ("journey" in root.dataset && !("warmed" in pin!.dataset)) return addEventListener("warmed", warm, { once: true });
    const p = pin!;
    p.dataset.warming = "";
    // (Inert: the window's own buttons take the pointer whatever holds them.)
    p.inert = true;
    p.style.translate = `0 ${Math.round(-p.getBoundingClientRect().top)}px`;
    /** The live window's parts, shown one at a time. */
    let bits: HTMLElement[] = [];
    warming = () => {
      for (const bit of bits) bit.style.removeProperty("visibility");
      morph.end();
      win.drive(null);
      delete p.dataset.warming;
      p.inert = false;
      p.style.translate = p.style.visibility = p.style.opacity = "";
    };
    // Both layouts, and the moment when the window has just the controls shared by both.
    const at = [0.02, 0.5, 0.75];
    const next = () => {
      // Prepare each layout hidden. Even a faint control moving after
      // it becomes visible counts as a layout shift.
      if (p.style.visibility) p.style.visibility = p.style.opacity = "";
      else if (bits[0]) bits.pop()!.style.visibility = "";
      else {
        // A few child controls set visibility:visible themselves. Hide their
        // whole layer too until the window has its new scale.
        p.style.visibility = "hidden";
        p.style.opacity = "0";
        if ((warmed = !at.length)) return stopWarm();
        win.drive(morph.frame({ ...G!.r1, ...G!.L }, { ...G!.r2, ...NARROW }, at.shift()!, { cx: innerWidth / 2, cy: innerHeight / 2 }));
        // The wide app, then the narrow one's lyrics after the lines wrap again.
        // The lyric panel sets its own visibility, independent of the main panel.
        bits = [...p.querySelectorAll<HTMLElement>(at[1] ? ".app > :is(.main, .queue), .lyrics" : ".lyrics")];
        for (const bit of bits) bit.style.visibility = "hidden";
      }
      requestAnimationFrame(() => warming && (warmTimer = window.setTimeout(next, p.style.visibility ? 130 : 35)));
    };
    next();
  }

  function measure() {
    stopWarm();
    if (!mq.matches) return;
    const vw = root.clientWidth;
    const vh = innerHeight;
    // The opening can end on a fractional pixel. Match the scroll position
    // the browser can land on so #app still shows the resting window.
    const top = Math.round(stage!.getBoundingClientRect().top + scrollY);
    // The frame's left edge: the composition's (first.ts), else where the first screen sits.
    const first = stage!.querySelector<HTMLElement>(".first")!;
    const fl = Number(first.dataset.fl) || first.getBoundingClientRect().left;
    caps[2].style.width = "";
    // Hold 1: the whole window, centred and large, its words under it, as wide as the window but
    // never narrower than a comfortable measure (measured at the width they will have: narrower,
    // they take another line, and the window gives way to them). The whole wide app wherever it
    // reads there (lyrics at 13 px or more), even where the first screen showed the narrow one;
    // else the first screen's own layout.
    const side = Math.max(fl, 40);
    const capMin = Math.min(vw - 2 * side, 416);
    const holdFor = (L: { w: number; h: number }) => {
      let w1 = Math.min(vw - 2 * side, L.w);
      let capW = w1;
      let roomH = 0;
      let s1 = 1;
      for (let i = 0; i < 3; i++) {
        capW = Math.max(capMin, w1);
        caps[0].style.width = `${Math.round(capW)}px`;
        roomH = vh - CAP_B - 20 - caps[0].offsetHeight - 28 - 24;
        s1 = Math.min(1, (vw - 2 * side) / L.w, roomH / L.h);
        if (Math.abs(L.w * s1 - w1) < 1) break;
        w1 = L.w * s1;
      }
      return { capW, roomH, s1 };
    };
    let L = { w: IDEAL.w, h: IDEAL.h };
    let { capW, roomH, s1 } = holdFor(L);
    if (24 * s1 < LYRICS_MIN && (win.home.w !== L.w || win.home.h !== L.h)) {
      L = { w: win.home.w, h: win.home.h };
      ({ capW, roomH, s1 } = holdFor(L));
    }
    let w1 = L.w * s1;
    let h1 = L.h * s1;
    if (Math.round(Math.max(capMin, w1)) !== Math.round(capW)) {
      capW = Math.max(capMin, w1);
      caps[0].style.width = `${Math.round(capW)}px`;
    }
    let r1 = { x: (vw - w1) / 2, y: CAP_B + 20 + Math.max(0, (roomH - h1) / 2), w: w1, h: h1, s: s1 };
    let cap0 = { x: (vw - capW) / 2, y: r1.y + h1 + 28 };
    const capW1 = caps[1].offsetWidth;
    // A short screen (1024 x 600): under its words the whole app came out smaller than the
    // narrow one of the next hold. There its words go beside it, as the next hold's do, when
    // that gives the window more room.
    const beside = (L: { w: number; h: number }) => Math.min(1, (vw - fl - capW1 - 96 - 24) / L.w, (vh - CAP_B - 56) / L.h);
    let Ls = { w: IDEAL.w, h: IDEAL.h };
    let ss = beside(Ls);
    if (24 * ss < LYRICS_MIN) {
      Ls = { w: win.home.w, h: win.home.h };
      ss = beside(Ls);
    }
    if (Ls.w * Ls.h * ss * ss > w1 * h1 * 1.1) {
      L = Ls;
      s1 = ss;
      w1 = L.w * s1;
      h1 = L.h * s1;
      caps[0].style.width = `${capW1}px`;
      const x = Math.max(fl + capW1 + 96, vw * 0.52 - w1 / 2);
      r1 = { x: Math.min(x, vw - w1 - 24), y: CAP_B + (vh - CAP_B - h1) / 2, w: w1, h: h1, s: s1 };
      cap0 = { x: fl, y: r1.y + h1 / 2 - caps[0].offsetHeight / 2 };
    }
    // Hold 2: the narrow window beside its words.
    const f2 = fitWindow({ w: Math.max(240, vw - fl - capW1 - 96 - 24), h: vh - CAP_B - 56 }, { want: NARROW });
    // A large screen: its words and the narrow window are one group in the middle of the frame,
    // the words 96 px from it. The window is the whole one resized, at the same scale: it grows
    // with the screen's height (to about 70 % of it) but never past the whole one's scale, so it
    // never reads bigger than the window before it. Elsewhere as it was.
    let s2 = f2.s;
    let capX1 = fl;
    const large = vw >= 1600;
    if (large) s2 = Math.min(s1, Math.max(s2, (vh * 0.7) / NARROW.h));
    const W2 = NARROW.w * s2;
    const H2 = NARROW.h * s2;
    let x2 = Math.max(fl + capW1 + 96, vw * 0.52 - W2 / 2);
    if (large) {
      capX1 = fl + Math.max(0, (vw - 2 * fl - (capW1 + 96 + W2)) / 2);
      x2 = capX1 + capW1 + 96;
    }
    const r2 = { x: Math.min(x2, vw - W2 - 24), y: CAP_B + (vh - CAP_B - H2) / 2, w: W2, h: H2, s: s2 };
    const firstLayout = !G;
    G = {
      top,
      L,
      r1,
      r2,
      caps: [
        cap0,
        { x: capX1, y: r2.y + H2 / 2 - caps[1].offsetHeight / 2 },
        { x: fl, y: CAP_B + (vh - CAP_B) / 2 - caps[2].offsetHeight / 2 },
      ],
    };
    if (firstLayout) {
      target = pictureAt(scrollY - top);
      clock = storyClock(target);
      lastP = target;
    }
    trayAt = null;
    render(lastP, true);
    wake();
    warmTimer ||= window.setTimeout(warm, 1100);
  }

  // ---- One picture of the story at `p` ----
  let userMin: { p: number } | null = null;
  let trayAt: { x: number; y: number } | null = null;
  let beat = false;
  let lastP = -1;
  // How far past the pin the flyout stays, measured when it opens.
  let flyRoom = innerHeight * 0.3;
  let lastGone = false;
  // A dismissed flyout stays dismissed until the visitor leaves this hold.
  function placeNote() {
    if (!stillNote || !songFly) return;
    if (!beat || !songFly.matches(":popover-open")) return hideNote(stillNote);
    const top = songFly.offsetTop;
    if (G) flyRoom = Math.max(0, chart.getBoundingClientRect().top + scrollY - G.top - LEN - top - songFly.offsetHeight - 24);
    if (!player.state.playing || player.state.waiting) return hideNote(stillNote);
    showNoteAt(stillNote, songFly.offsetLeft + songFly.offsetWidth + 12, top + 36);
  }
  let sounding = false;
  player.subscribe((s) => {
    const next = s.playing && !s.waiting;
    if (sounding === next) return;
    sounding = next;
    if (beat) requestAnimationFrame(placeNote);
  });
  songFly?.addEventListener("toggle", placeNote);
  if (songFly) new ResizeObserver(placeNote).observe(songFly);
  function render(p: number, force = false) {
    if (!G) return;
    // Past its end the stage scrolls away with the tray's words still in sight: the flyout
    // stays with them, and goes as the chart comes up to it, or as a heading over the chart shows
    // (heads, above), so the screen is never the figure alone.
    // (Where the page is now, read here: a load straight to a section below, #kept, comes with
    // no scroll event to tell the handler, and from the top the tray's beat would open far past it.)
    const distance = Math.round(scrollY) - G.top - LEN;
    const gone = distance > 0 && distance > (stacked.matches ? Math.min(flyRoom, apart().y * heads()) : flyRoom);
    if (p === lastP && gone === lastGone && !force) return carryMemory(distance);
    const out = wordsGone(p);
    const changeHero = force || wordsGone(lastP) !== out;
    lastP = p;
    lastGone = gone;
    // The story moves its words (a selection in them is drawn again, src/scripts/selection.ts).
    dispatchEvent(new Event("placechange"));
    const { a, b, c } = phases(p);
    // The flyout takes over as the shrinking window crosses half opacity.
    const inBeat = c >= 0.9 && !gone;
    if (inBeat && (force || !beat)) requestAnimationFrame(placeNote);
    if (songFly && inBeat !== beat) {
      beat = inBeat;
      if (inBeat && !songFly.matches(":popover-open")) {
        // Marked first: the bar places the story's flyout under the capsule's song.
        songFly.dataset.story = "";
        songFly.dataset.into = "";
        songFly.showPopover();
      } else if (!inBeat) endBeat();
    }
    // The first screen's words leave first (keys that were in them go on from the steps).
    if (p > 2) fitTrayWords();
    if (changeHero) for (const el of hero) {
      el.style.opacity = out ? String(1 - out) : "";
      if (!hand(el)) el.style.translate = out ? `0 ${(-out * 12).toFixed(1)}px` : "";
      const gone = out > 0.5;
      if (gone && !el.inert && el.contains(document.activeElement)) steps?.focus({ preventScroll: true });
      if (el.inert !== gone) el.inert = gone;
      // Gone, its live parts (the playing sleeve's mark) hold still.
      el.toggleAttribute("data-away", gone);
    }
    caps.forEach((cap, i) => {
      const o = captionOpacity(i, p);
      cap.style.opacity = o.toFixed(3);
      cap.style.visibility = o > 0.01 ? "visible" : "hidden";
      cap.style.transform = `translate(${G!.caps[i].x}px, ${(G!.caps[i].y + (1 - o) * 8).toFixed(1)}px)`;
    });

    carryMemory(distance);

    // A window in the tray by the visitor's hand comes back once the page moves on.
    if (win.minimised) {
      if (!userMin) userMin = { p };
      else if (Math.abs(p - userMin.p) > 0.15) {
        userMin = null;
        player.restore();
      }
      if (win.minimised) return morph.end();
    } else userMin = null;

    if (p <= 0) {
      morph.end();
      win.drive(null);
      return;
    }
    // Leaving the first screen, the visitor's placement (dragged, maximised) is carried along;
    // once the window is whole in hold 1 it is forgotten, and the first screen gets it home.
    if (a >= 1) win.forget();
    if (c > 0) {
      morph.end();
      const t = trayAt ??= win.trayPoint();
      const s = G.r2.s * lerp(1, 0.08, c);
      const cx = lerp(G.r2.x + G.r2.w / 2, t.x, c);
      const cy = lerp(G.r2.y + G.r2.h / 2, t.y, c);
      const x = cx - (NARROW.w * s) / 2;
      const y = cy - (NARROW.h * s) / 2;
      return win.drive({ ...NARROW, x, y, s, o: 1 - seg(c, 0.8, 1) }, G.r2.s);
    }
    trayAt = null;
    const whole = { ...G.r1, ...G.L };
    const from = b ? whole : win.rested;
    const to = b ? { ...G.r2, ...NARROW } : whole;
    const t = b || a;
    if (t < 1 && (from.w !== to.w || from.h !== to.h)) {
      return win.drive(morph.frame(from, to, t));
    }
    morph.end();
    const s = lerp(from.s, to.s, t);
    win.drive({ ...to, x: lerp(from.x, to.x, t), y: lerp(from.y, to.y, t), s, o: 1 }, s);
  }

  let target = 0;
  let clock = storyClock(0);
  let quick = false;
  let raf = 0;
  let last = 0;
  function frame(now: number) {
    raf = 0;
    if (!G) return;
    const y = scrollY - G.top;
    if (Math.abs(y - RESTS[target]) > 1) sceneWheel.cancel(wheel);
    target = pictureAt(y, target);
    // A section link or a jump past the pin must leave the right picture
    // under the opening or the chart, even on the first frame there.
    if (lastP !== target && (y < -1 || y > LEN + 1 || root.style.scrollBehavior === "smooth")) clock = storyClock(target);
    const p = clock(target, last ? now - last : 0, quick);
    render(p);
    last = p === target ? 0 : now;
    if (p !== target) wake();
    else {
      quick = false;
      sceneWheel.finish(wheel);
    }
  }
  function wake() {
    if (!raf) raf = requestAnimationFrame(frame);
  }
  addEventListener("scroll", () => {
    if (!G) return;
    deferWarm();
    wake();
  }, { passive: true });

  // The scroll picks only the next picture. Its clock signals when a
  // waiting turn can pick another, including one back to the opening.
  const wheel = {
    move(way: number, hurry: boolean, delta: number) {
      if (!G) return false;
      const y = scrollY - G.top;
      // Coming back from the page below, land on the tray first.
      const below = y > LEN + 1;
      if (y < -1 || (below && y + delta > LEN + 1)) return false;
      const next = below ? RESTS.length - 1 : pictureAt(y, target) + way;
      if (RESTS[next] === undefined) return false;
      target = next;
      quick = hurry;
      scrollTo({ top: G.top + RESTS[next], behavior: "instant" });
      wake();
      return true;
    },
    hurry() {
      quick = true;
    },
    stop() {
      quick = false;
    },
  };
  // The next section's memory figure lies over the stage as it lets go.
  sceneWheel.bind(wheel, stage, siteBar, document.getElementById("light"));
  for (const type of ["wheel", "touchstart", "pointerdown", "keydown", "click"])
    addEventListener(type, deferWarm, { passive: true, capture: true });

  // ---- On and off with the screen's size and the visitor's motion setting ----
  const apply = () => {
    stopWarm();
    root.toggleAttribute("data-story", mq.matches);
    if (mq.matches) requestAnimationFrame(measure);
    else {
      sceneWheel.cancel(wheel);
      G = null;
      carryMemory(0);
      last = 0;
      beat = false;
      endBeat();
      morph.end();
      win.drive(null);
      // Only what the story set: the shelf's own style holds its place (first.ts), and
      // clearing all of it left the sleeves at the screen's corner wherever the story is off
      // (reduced motion, a short window).
      for (const el of [...hero, ...caps]) {
        el.style.opacity = "";
        if (hero.includes(el)) {
          el.inert = false;
          el.removeAttribute("data-away");
        }
        if (!hand(el)) for (const p of ["translate", "transform", "visibility"]) el.style.removeProperty(p);
      }
    }
  };

  win.onLayout(() => {
    if (!warming) requestAnimationFrame(measure);
  });
  if (siteBar)
    new MutationObserver(() => {
      if (G && !G.trayFit && lastP > 2) render(lastP, true);
    }).observe(siteBar, { attributes: true, attributeFilter: ["data-state"] });
  // On the first frame: a width query needs the page's layout to answer, and listening asks it.
  requestAnimationFrame(() => {
    mq.addEventListener("change", apply);
    apply();
  });
}

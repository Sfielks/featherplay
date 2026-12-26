// The bar is open at the top and a capsule everywhere below it. CSS lays out
// both states. The glide starts from the parts' current positions and speeds,
// even when it reverses. Measure once per change, never per frame.

import type { Player } from "../demo/player";
import { bindMoves } from "./moves";
import { otherTheme, setTheme } from "./theme";
import { visitorMoved } from "./settled";

type BarState = "docked" | "capsule";

/** The movement: a spring without a bounce (the opening follows the scroll by the same one), at its place
 *  by `GLIDE_MS`. */
const GLIDE_MS = 400;
const STIFF = 19;
const STEPS = 24;
/** What is left of the way after `s` seconds, and what a speed (1 a second) at the start adds to it. */
const left = (s: number) => (1 + STIFF * s) * Math.exp(-STIFF * s);
const carried = (s: number) => s * Math.exp(-STIFF * s);
/** Both at even steps, the last of them nothing. */
const CURVE = Array.from({ length: STEPS + 1 }, (_, i) => {
  const s = (GLIDE_MS / 1000) * (i / STEPS);
  const end = i / STEPS;
  return [left(s) - left(GLIDE_MS / 1000) * end, carried(s) - carried(GLIDE_MS / 1000) * end] as const;
});
/** A name goes before the parts have closed up on it, and comes once they have made room. */
const GONE = 0.66;
const ROOM = 0.34;
/** A whole part, whose place another one takes, sooner and later; the lit section's name too, which waits
 *  for its pill. */
const PART_GONE = 0.76;
const PART_ROOM = 0.2;
const goes = (left: number, gone: number) => Math.max(0, (left - gone) / (1 - gone));
const comes = (left: number, room: number) => Math.max(0, 1 - left / room);
/** Windows: a tooltip after the pointer rests 400 ms; at once if one was showing just now. */
const TIP_DELAY = 400;
const TIP_RESHOW = 500;

const reduced = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

// Each desk supplies its player, so the static pages never import the demo.
export function startBar(player: Player | null) {
  const bar = document.querySelector<HTMLElement>("[data-site-bar]");
  if (bar) bindBar(bar, player);
  // The mark answers a song starting: play after a pause, or another song while playing.
  bindMoves(
    player
      ? (start) => {
          let was = player.state.playing;
          let song = player.state.song?.id;
          player.subscribe((s) => {
            if (s.playing && (!was || s.song?.id !== song)) start();
            was = s.playing;
            song = s.song?.id;
          });
        }
      : undefined,
  );
}

/** Pages without the app have no song or desktop menu. */
function bindBar(bar: HTMLElement, player: Player | null) {
  const row = bar.querySelector<HTMLElement>("[data-row]")!;
  const parts = () => [...row.querySelectorAll<HTMLElement>("[data-part]")];
  let state: BarState = bar.dataset.state === "capsule" ? "capsule" : "docked";

  const ground = row.querySelector<HTMLElement>("[data-ground]")!;

  /** A change under way: its animations, and how each thing in it moves (`d` px off its place at the
   *  start, `v` px a second). */
  type Way = { d: number[]; v: number[] };
  let gliding: Animation[] = [];
  let ways = new Map<Element, Way>();
  /** How fast it is moving now. */
  const speed = (el: Element, n: number) => {
    const s = Number(gliding[0]?.currentTime ?? 0) / 1000;
    const way = ways.get(el);
    if (!way || s >= GLIDE_MS / 1000) return Array<number>(n).fill(0);
    const e = Math.exp(-STIFF * s);
    return way.d.map((d, i) => -d * STIFF * STIFF * s * e + way.v[i] * (1 - STIFF * s) * e);
  };
  /** Everything at rest, as the CSS has it. */
  const finish = () => {
    const was = gliding;
    gliding = [];
    ways.clear();
    for (const a of was) a.cancel();
    for (const el of row.querySelectorAll<HTMLElement>("[data-leaving], [data-unseen]")) {
      el.removeAttribute("data-leaving");
      el.removeAttribute("data-unseen");
      for (const k of LETTERS) el.style[k] = "";
    }
  };

  /** A name on its way out keeps the letters of the layout it was in. */
  const NAMES = ".bn, .lbl";
  const LETTERS = ["fontSize", "fontWeight", "letterSpacing"] as const;
  /** What a part is made of. (The theme's icons turn by themselves, in its middle.) */
  const inks = (part: Element) => (part.matches(".b-theme") ? [] : [...part.children]);
  type Look = { x: number; y: number; w: number; h: number; o: number; v: number[]; letters?: string[] };
  /** Where everything is now (null: not there; a hidden name is 1 px wide), its middle and its size. */
  const look = (els: Element[]) =>
    new Map(
      els.map((el) => {
        const r = el.getBoundingClientRect();
        if (r.width <= 2) return [el, null];
        const c = getComputedStyle(el);
        const l: Look = { x: r.left + r.width / 2, y: r.top + r.height / 2, w: r.width, h: r.height, o: Number(c.opacity), v: speed(el, 2) };
        if (el.matches(NAMES)) l.letters = LETTERS.map((k) => c[k]);
        return [el, l];
      }),
    );
  const box = (el: Element) => {
    const r = el.getBoundingClientRect();
    return [r.left, r.top, r.right, r.bottom];
  };
  /** The lit section's pill, a layer of its link (Bar.astro). */
  const lit = () => (bar.dataset.state === "capsule" ? row.querySelector<HTMLElement>('.b-sec[aria-current="true"]') : null);
  const pillNow = (link: HTMLElement) => {
    const [l, , r] = box(link);
    const c = getComputedStyle(link, "::after");
    return { l: l + (parseFloat(c.left) || 0), r: r - (parseFloat(c.right) || 0), o: Number(c.opacity) };
  };

  /** Changes the layout, and moves everything from where it was to its new place. */
  function relayout(change: () => void, animate = true) {
    if (!animate || reduced()) {
      finish();
      change();
      return;
    }
    const list = parts();
    const all = list.flatMap((p) => [p, ...inks(p)]);
    const was = look(all);
    const from = { box: box(ground), round: parseFloat(getComputedStyle(ground).borderTopLeftRadius) || 0, v: speed(ground, 4) };
    const wasLit = lit();
    const pill = wasLit && was.get(wasLit) && pillNow(wasLit);
    finish();
    change();
    const is = look(all);
    // What the new layout leaves out stays for its way out, over the row: a part as it was made up.
    const leave = (el: Element) => {
      el.toggleAttribute("data-leaving", true);
      was.get(el)!.letters?.forEach((v, i) => ((el as HTMLElement).style[LETTERS[i]] = v));
    };
    for (const p of list) {
      const gone = !!was.get(p) && !is.get(p);
      if (gone) leave(p);
      for (const ink of inks(p)) {
        const there = gone ? ink.getBoundingClientRect().width > 2 : !!is.get(ink);
        if (was.get(ink) && !there) leave(ink);
        else if (gone && !was.get(ink)) ink.toggleAttribute("data-unseen", true);
      }
    }
    const out = look(all.filter((el) => el.closest("[data-leaving]")));

    const go = (el: Element, frames: (left: number, carried: number) => Keyframe, pseudoElement?: string) =>
      gliding.push(el.animate(CURVE.map(([l, c]) => frames(l, c)), { duration: GLIDE_MS, fill: "forwards", pseudoElement }));
    /** `el` from `d` off `to`, which is off its own place by what a leaving thing's way is. */
    const move = (el: Element, d: number[], v: number[], to = [0, 0], fade?: (left: number) => number) => {
      if (!fade && Math.abs(d[0]) < 0.5 && Math.abs(d[1]) < 0.5 && !v[0] && !v[1]) return;
      ways.set(el, { d, v });
      go(el, (l, c) => ({
        translate: d.map((d, i) => `${(to[i] + d * l + v[i] * c).toFixed(2)}px`).join(" "),
        ...(fade && { opacity: fade(l) }),
      }));
    };
    const fadeOut = (o: number, gone = GONE) => (l: number) => o * goes(l, gone);
    /** (One caught on its way out comes back from there.) */
    const fadeIn = (o: number, full = 1, room = pill && lit() ? PART_ROOM : ROOM) => (l: number) => (o > 0.02 ? o + (full - o) * (1 - l) : full * comes(l, room));
    const fades = (a: Look, b: Look) => (Math.abs(a.o - b.o) > 0.02 ? fadeIn(a.o, b.o) : undefined);

    /** The point a part is moved by, in both layouts: its icon where that is in both, so it never jumps;
     *  Download's end, which the ground's own is nearest. */
    const holds = (p: Element, a: Look, b: Look) => {
      if (p.matches("[data-dl]")) return [[a.x + a.w / 2, a.y], [b.x + b.w / 2, b.y]];
      const ink = inks(p).find((i) => was.get(i) && is.get(i));
      const [m, n] = ink ? [was.get(ink)!, is.get(ink)!] : [a, b];
      return [[m.x, m.y], [n.x, n.y]];
    };
    /** How far each part that is in both goes; one that isn't goes with the next that is. */
    const shift = list.map((p) => {
      const [a, b] = [was.get(p), is.get(p)];
      if (!a || !b) return null;
      const [m, n] = holds(p, a, b);
      return { m, n, d: [m[0] - n[0], m[1] - n[1]], v: a.v };
    });
    list.forEach((p, i) => {
      const [a, b] = [was.get(p), is.get(p)];
      if (!a && !b) return;
      const by = shift[i] ?? shift.slice(i).find(Boolean) ?? shift.slice(0, i).findLast(Boolean);
      const d = by?.d ?? [0, 0];
      if (a && b) {
        move(p, d, a.v, undefined, fades(a, b));
        const { m, n } = shift[i]!;
        for (const ink of inks(p)) {
          const [x, y] = [was.get(ink), is.get(ink)];
          if (x && y) move(ink, [x.x - m[0] - (y.x - n[0]), x.y - m[1] - (y.y - n[1])], x.v, undefined, fades(x, y));
          else if (y) move(ink, [0, 0], [0, 0], undefined, fadeIn(0));
          else if (x) {
            const z = out.get(ink);
            // (Its left edge: a name's letters start where they did.)
            if (z) move(ink, [0, 0], [0, 0], [x.x - x.w / 2 - m[0] - (z.x - z.w / 2 - n[0]), x.y - m[1] - (z.y - n[1])], fadeOut(x.o));
          }
        }
      } else if (b) move(p, d, [0, 0], undefined, fadeIn(0, 1, PART_ROOM));
      else {
        const z = out.get(p);
        if (!z) return;
        move(p, d, by?.v ?? [0, 0], [a!.x - z.x - d[0], a!.y - z.y - d[1]], fadeOut(a!.o, PART_GONE));
        for (const ink of inks(p)) {
          const [x, y] = [was.get(ink), out.get(ink)];
          if (x && y) move(ink, [0, 0], [0, 0], [x.x - a!.x - (y.x - z.x), x.y - a!.y - (y.y - z.y)], () => x.o);
        }
      }
    });

    // The ground, by its own edges: its corners are always true.
    const [rowBox, to] = [box(row), box(ground)];
    const round = parseFloat(getComputedStyle(ground).borderTopLeftRadius) || 0;
    const d = from.box.map((v, i) => v - to[i]);
    if (d.some((v) => Math.abs(v) > 0.5)) {
      ways.set(ground, { d, v: from.v });
      go(ground, (l, c) => {
        const at = to.map((v, i) => v + d[i] * l + from.v[i] * c - rowBox[i]);
        return {
          inset: `${at[1].toFixed(2)}px ${(-at[2]).toFixed(2)}px ${(-at[3]).toFixed(2)}px ${at[0].toFixed(2)}px`,
          borderRadius: `${(round + (from.round - round) * l).toFixed(2)}px`,
        };
      });
    }

    // The pill, from the section it was on to the one it is on; it comes and goes where it has no other.
    const nowLit = lit();
    const at = nowLit ?? wasLit;
    // (Where its link rests: that one is on its way already.)
    const rest = at && is.get(at);
    if (at && rest) {
      const own = shift[list.indexOf(at)]?.d[0] ?? 0;
      const [dl, dr] = pill ? [pill.l - (rest.x - rest.w / 2) - own, rest.x + rest.w / 2 + own - pill.r] : [0, 0];
      const [o0, o1] = [pill?.o ?? 0, nowLit ? 1 : 0];
      go(at, (l) => ({ left: `${(dl * l).toFixed(2)}px`, right: `${(dr * l).toFixed(2)}px`, opacity: o1 + (o0 - o1) * l }), "::after");
    }

    if (!gliding.length) return;
    const last = gliding[0];
    last.onfinish = () => {
      if (gliding[0] === last) finish();
    };
  }

  const app = document.getElementById("app");
  const phone = matchMedia("(width < 761px)");
  let first = true;
  function syncBar() {
    // The home page on a phone keeps its opening header throughout.
    const top = phone.matches ? !!app || scrollY <= 8 : scrollY <= 0;
    const next = top ? "docked" : "capsule";
    if (next === state) return;
    state = next;
    // The browser may restore a scroll position after the first paint.
    const instant = first || !visitorMoved();
    if (instant) bar.toggleAttribute("data-instant", true);
    hideTip();
    // A flyout the pointer opened goes with the old layout; one opened by a click, or by the
    // story's beat in the tray (data-story), stays and follows its part.
    for (const f of flyouts) if (f.matches(":popover-open") && !held.has(f) && !f.hasAttribute("data-story")) f.hidePopover();
    relayout(() => (bar.dataset.state = next), !instant);
    bar.dispatchEvent(new CustomEvent("barstate", { detail: next }));
    if (!instant) return;
    void bar.offsetWidth;
    requestAnimationFrame(() => bar.removeAttribute("data-instant"));
  }

  const sentinel = document.querySelector("[data-bar-sentinel]");
  addEventListener("scroll", syncBar, { passive: true });
  // The first answer, once the page is where it starts.
  if (sentinel) {
    new IntersectionObserver((_, seen) => {
      seen.disconnect();
      syncBar();
      bar.toggleAttribute("data-ready", true);
      first = false;
    }).observe(sentinel);
  }
  // A resize lands everything where its CSS puts it at once.
  addEventListener("resize", () => {
    syncBar();
    finish();
    for (const a of ground.getAnimations({ subtree: true })) a.finish();
  });

  // ---- The section on screen, lit (the capsule shows its name) ----
  // (The row's links and the sections flyout's: both lit.)
  const links = [...bar.querySelectorAll<HTMLAnchorElement>("[data-sec]")];
  // The sections' one part (where the row doesn't fit) wears the icon of the section on screen.
  const nowIcons = [...bar.querySelectorAll<SVGElement>("[data-secs] svg[data-for]")];
  const sections = [...document.querySelectorAll<HTMLElement>("main > section[id], main > [data-stage]")];
  if (links.length) {
    const ids = new Set(links.map((a) => a.dataset.sec));
    let shown: string | null = null;
    let inView: HTMLElement | null = null;
    // The first answer (a load part-way down) is drawn at once: nothing glides on load.
    const born = performance.now();
    const draw = () => {
      // A section may stand for another's link (What it leaves out is part of the numbers,
      // Make it yours of the features).
      const key = inView?.dataset.barSec ?? inView?.id ?? "";
      const id = ids.has(key) ? key : null;
      // The download at the foot has no link of its own: Download itself is the place.
      const dlHere = bar.querySelector<HTMLElement>("[data-dl]");
      if (key === "download") dlHere?.setAttribute("aria-current", "true");
      else dlHere?.removeAttribute("aria-current");
      if (id === shown) return;
      shown = id;
      relayout(() => {
        for (const a of links) {
          if (a.dataset.sec === id) a.setAttribute("aria-current", "true");
          else a.removeAttribute("aria-current");
        }
        // Between the sections (the download at the foot), the last one it was.
        if (id) for (const svg of nowIcons) svg.toggleAttribute("data-on", svg.dataset.for === id);
      }, state === "capsule" && performance.now() - born > 500);
    };
    const io = new IntersectionObserver(
      (es) => {
        for (const e of es) if (e.isIntersecting) inView = e.target as HTMLElement;
        // A jump to the page's foot can leave a section with none on that line (what is under the last
        // one is there, and the last one above it): the last one above the line, then.
        if (es.some((e) => e.target === inView && !e.isIntersecting)) inView = sections.findLast((s) => s.getBoundingClientRect().top <= innerHeight * 0.45) ?? null;
        draw();
      },
      { rootMargin: "-45% 0px -55% 0px" },
    );
    for (const s of sections) io.observe(s);
  }

  /** The mouse comes onto a part by moving. A part that comes under a resting mouse (a section's link
   *  is pressed at the top and the bar draws in) says and opens nothing until the mouse moves. (WebKit
   *  tells of a move there all the same, at the very place the mouse was.) */
  let mouse = "";
  const placed = (e: PointerEvent) => `${e.clientX} ${e.clientY}`;
  for (const type of ["pointermove", "pointerdown"] as const) addEventListener(type, (e) => (mouse = placed(e)), { passive: true });
  const movedOnto = (el: HTMLElement, fn: () => void) => {
    let on = false;
    el.addEventListener("pointermove", (e) => {
      if (on || e.pointerType !== "mouse" || placed(e) === mouse) return;
      on = true;
      fn();
    });
    el.addEventListener("pointerdown", () => (on = true));
    el.addEventListener("pointerleave", () => (on = false));
  };

  // ---- Windows' tooltips ----
  const tip = bar.querySelector<HTMLElement>("[data-bar-tip]")!;
  let tipTimer = 0;
  let tipFor: HTMLElement | null = null;
  let tipLast = -1e9;
  const showTip = (el: HTMLElement, now = false) => {
    clearTimeout(tipTimer);
    tipFor = el;
    const go = () => {
      if (tipFor !== el || flyouts.some((f) => f.matches(":popover-open"))) return;
      tip.textContent = el.dataset.tip ?? el.getAttribute("aria-label") ?? "";
      const r = el.getBoundingClientRect();
      const base = row.getBoundingClientRect().bottom + 8;
      const w = tip.offsetWidth;
      const vw = document.documentElement.clientWidth;
      tip.style.translate = `${Math.round(Math.min(Math.max(8, r.left + r.width / 2 - w / 2), vw - w - 8))}px ${Math.round(base)}px`;
      tip.toggleAttribute("data-on", true);
      tipLast = performance.now();
    };
    if (now || performance.now() - tipLast < TIP_RESHOW) go();
    else tipTimer = window.setTimeout(go, TIP_DELAY);
  };
  function hideTip() {
    clearTimeout(tipTimer);
    if (tipFor && tip.hasAttribute("data-on")) tipLast = performance.now();
    tipFor = null;
    tip.removeAttribute("data-on");
  }
  for (const el of bar.querySelectorAll<HTMLElement>("[data-tip], [data-theme-toggle]")) {
    movedOnto(el, () => showTip(el));
    el.addEventListener("pointerleave", hideTip);
    el.addEventListener("focus", () => el.matches(":focus-visible") && showTip(el, true));
    el.addEventListener("blur", hideTip);
    el.addEventListener("pointerdown", hideTip);
  }
  // Escape puts a tooltip away (WCAG 1.4.13).
  document.addEventListener("keydown", (e) => e.key === "Escape" && hideTip());

  // ---- The flyouts: popovers under their part ----
  const songFly = bar.querySelector<HTMLElement>("#fly-song");
  const dlFly = bar.querySelector<HTMLElement>("#fly-dl")!;
  const secsFly = bar.querySelector<HTMLElement>("#fly-secs");
  const flyouts = [songFly, dlFly, secsFly].filter((f): f is HTMLElement => !!f);
  const np = bar.querySelector<HTMLElement>("[data-np]");
  const dl = bar.querySelector<HTMLElement>("[data-dl]")!;
  const secs = bar.querySelector<HTMLElement>("[data-secs]");
  // A section picked from the flyout: it goes, and the page glides there (anchors.ts).
  secsFly?.addEventListener("click", (e) => {
    if ((e.target as Element).closest("[data-secs-go]")) secsFly.hidePopover();
  });
  /** Flyouts opened by something other than the pointer resting (kept on a state change). */
  const held = new Set<HTMLElement>();
  const shows = (el: HTMLElement) => el.getClientRects().length > 0 && getComputedStyle(el).visibility !== "hidden";
  /** Where a part rests in its layout: its box less the glide it may be in the middle of. */
  const restRect = (el: HTMLElement) => {
    const r = el.getBoundingClientRect();
    const part = el.closest<HTMLElement>("[data-part]");
    const t = part ? getComputedStyle(part).translate : "none";
    const [dx = 0, dy = 0] = t === "none" ? [] : t.split(" ").map((v) => parseFloat(v) || 0);
    return { left: r.left - dx, top: r.top - dy, width: r.width, height: r.height };
  };
  /** Before it shows (beforetoggle: not laid out yet, so its CSS width, 22rem at most) and again
   *  once it has (toggle, its real width). */
  const place = (fly: HTMLElement, early = false) => {
    // (The home page's sections on a phone rise from the screen's foot: Bar.astro. The bar has no
    // song and no files there.)
    if (app && phone.matches) {
      fly.removeAttribute("style");
      if (fly !== secsFly) fly.hidePopover();
      return;
    }
    const part = fly === songFly ? np : fly === secsFly ? secs : dl;
    if (!part || !shows(part)) {
      if (!early) fly.hidePopover();
      return;
    }
    const r = restRect(part);
    const vw = document.documentElement.clientWidth;
    fly.style.maxWidth = `${vw - 16}px`;
    const w = fly.offsetWidth || Math.min(22 * 16, vw - 16);
    // On a phone the flyout is nearly the screen's width: in its middle, as the capsule is
    // (under its part it sat off to one side). Elsewhere under its part.
    const left = phone.matches ? Math.round((vw - w) / 2) : Math.round(Math.max(8, Math.min(r.left + r.width / 2 - w / 2, vw - w - 8)));
    const top = Math.round(row.getBoundingClientRect().bottom + 8);
    fly.style.left = `${left}px`;
    fly.style.top = `${top}px`;
    // Its part's middle, from its own corner: where the story's flyout comes from and goes to.
    fly.style.setProperty("--ox", `${Math.round(r.left + r.width / 2 - left)}px`);
    fly.style.setProperty("--oy", `${Math.round(r.top + r.height / 2 - top)}px`);
  };
  // A phone's list slides away (Bar.astro). Safari takes a closed popover off the screen at once, so
  // there a copy of it goes down in its place.
  let away: HTMLElement | undefined;
  const slideAway = () => {
    if (!secsFly || !phone.matches || !("app" in document.documentElement.dataset) || CSS.supports("overlay", "auto") || reduced()) return;
    const copy = (away = secsFly.cloneNode(true) as HTMLElement);
    copy.removeAttribute("id");
    copy.popover = "manual";
    copy.inert = true;
    copy.style.transition = "none";
    secsFly.after(copy);
    copy.showPopover();
    copy.scrollTop = secsFly.scrollTop;
    copy.animate({ opacity: [1, 0] }, { duration: 245, pseudoElement: "::backdrop", fill: "forwards" });
    copy.animate({ translate: ["0 0", "0 100%"] }, { duration: 245, easing: "cubic-bezier(.36, 0, .79, .43)", fill: "forwards" }).onfinish = () => copy.remove();
  };
  for (const fly of flyouts) {
    fly.addEventListener("beforetoggle", (e) => {
      if (fly === secsFly) away?.remove();
      if ((e as ToggleEvent).newState !== "open") return;
      if (!fly.hasAttribute("data-story")) delete fly.dataset.into;
      place(fly, true);
    });
    fly.addEventListener("toggle", (e) => {
      const open = (e as ToggleEvent).newState === "open";
      if (open) {
        place(fly);
        hideTip();
      } else {
        held.delete(fly);
        // (Not before: no popover may open while another closes.)
        if (fly === secsFly && (e as ToggleEvent).oldState === "open") slideAway();
      }
      if (fly === songFly) np?.setAttribute("aria-expanded", String(open));
      else if (fly === secsFly) secs?.setAttribute("aria-expanded", String(open));
      else dl.setAttribute("aria-expanded", String(open));
    });
  }
  // A resize or a turn of the phone: the open flyouts go under their parts again.
  let placeFrame = 0;
  addEventListener("resize", () => {
    cancelAnimationFrame(placeFrame);
    placeFrame = requestAnimationFrame(() => {
      for (const f of flyouts) if (f.matches(":popover-open")) place(f);
    });
  });
  if (songFly && np) np.addEventListener("click", () => held.add(songFly));
  // The theme toggle is for looking at what is open in its new colours: a press on it keeps the
  // flyouts that were open. The browser's light dismiss closes them on the press; they are
  // shown again from the click, in the same task, so no frame is drawn without them. (Noted
  // as the pointer comes onto the toggle, before the press closes anything.)
  const themeToggle = bar.querySelector<HTMLElement>("[data-theme-toggle]");
  let kept = new Set<HTMLElement>();
  const note = () => {
    for (const f of flyouts) if (f.matches(":popover-open")) kept.add(f);
  };
  themeToggle?.addEventListener("pointerover", () => {
    kept = new Set();
    note();
  });
  themeToggle?.addEventListener("pointerdown", note, true);
  themeToggle?.addEventListener("click", () => {
    for (const f of kept) if (!f.matches(":popover-open")) f.showPopover();
    kept = new Set();
  });
  // A change of state: placed for the new layout at once (where the parts will rest, not where
  // their glide starts).
  bar.addEventListener("barstate", () => {
    for (const f of flyouts) if (f.matches(":popover-open")) place(f);
  });

  // Download opens on hover and stays open when pressed.
  const openDownloads = () => {
    if (dlFly.matches(":popover-open")) place(dlFly);
    else dlFly.showPopover();
  };
  let restTimer = 0;
  let leaveTimer = 0;
  movedOnto(dl, () => {
    clearTimeout(restTimer);
    clearTimeout(leaveTimer);
    restTimer = window.setTimeout(openDownloads, dlFly.matches(":popover-open") ? 0 : 280);
  });
  for (const el of [dl, dlFly])
    el.addEventListener("pointerleave", () => {
      clearTimeout(restTimer);
      clearTimeout(leaveTimer);
      leaveTimer = window.setTimeout(() => {
        if (held.has(dlFly) || dlFly.matches(":hover") || dl.matches(":hover") || dlFly.contains(document.activeElement)) return;
        if (dlFly.matches(":popover-open")) dlFly.hidePopover();
      }, 260);
    });
  // A press on Download opens its files (its chevron says it will), and a second press, once
  // they are held open, puts them away. Without script, or a press that opens a new tab, it
  // stays the link to the Download section.
  // (The browser's light dismiss closes it as the press ends, just before the click: whether it
  // was held open is noted as the press begins.)
  let heldAtPress: boolean | null = null;
  const heldOpen = () => dlFly.matches(":popover-open") && held.has(dlFly);
  dl.addEventListener("pointerdown", () => (heldAtPress = heldOpen()));
  dl.addEventListener("click", (e) => {
    const was = heldAtPress ?? heldOpen();
    heldAtPress = null;
    if (e.button !== 0 || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
    e.preventDefault();
    clearTimeout(restTimer);
    if (was) {
      if (dlFly.matches(":popover-open")) dlFly.hidePopover();
      return;
    }
    held.add(dlFly);
    openDownloads();
  });
  // Download's flyout opens for the keyboard too, and Tab goes on into it (it follows the link).
  dl.addEventListener("focus", () => dl.matches(":focus-visible") && openDownloads());
  dlFly.addEventListener("focusout", () =>
    setTimeout(() => {
      if (!dlFly.contains(document.activeElement) && document.activeElement !== dl && dlFly.matches(":popover-open")) dlFly.hidePopover();
    }),
  );
  dl.addEventListener("blur", () =>
    setTimeout(() => {
      if (!dlFly.contains(document.activeElement) && !dl.matches(":hover") && dlFly.matches(":popover-open")) dlFly.hidePopover();
    }),
  );

  // ---- A phone, on the pages without the app: the capsule steps up out of the reading while the
  // page moves down, and is back as soon as it moves up. Never while one of its flyouts is open or it holds focus.
  if (!app) {
    let lastY = scrollY;
    let floating = state === "capsule";
    let width = innerWidth;
    // Reflow can move the page under the same paragraph. Keep the controls
    // available across that change, including the scroll event it produces.
    const resetWidth = () => {
      if (width === innerWidth) return;
      width = innerWidth;
      lastY = scrollY;
      bar.removeAttribute("data-tucked");
    };
    addEventListener("resize", resetWidth);
    addEventListener(
      "scroll",
      () => {
        resetWidth();
        const floated = floating;
        floating = state === "capsule";
        const dy = scrollY - lastY;
        if (Math.abs(dy) < 8) return;
        lastY = scrollY;
        const busy = flyouts.some((f) => f.matches(":popover-open")) || bar.matches(":focus-within");
        bar.toggleAttribute("data-tucked", phone.matches && floated && floating && dy > 0 && !busy);
      },
      { passive: true },
    );
  }

  if (!player || !songFly || !np) return;
  bar.querySelector("[data-show-window]")?.addEventListener("click", () => {
    player.restore();
    songFly.hidePopover();
    if (app && Math.abs(app.getBoundingClientRect().top) > 8) location.hash = "app";
  });

  // ---- The song: the capsule's cover and name, the queue's current row ----
  const npCover = bar.querySelector<HTMLImageElement>("[data-np-cover]");
  const rows = [...bar.querySelectorAll<HTMLElement>(".fq")];
  let shownSong = "";
  player.subscribe((s) => {
    if (!s.song || s.song.id === shownSong) return;
    shownSong = s.song.id;
    if (npCover) npCover.src = s.song.cover;
    np.setAttribute("aria-label", `${s.song.title}: the song and the player`);
    for (const r of rows) {
      if (r.dataset.song === s.song.id) r.setAttribute("aria-current", "true");
      else r.removeAttribute("aria-current");
    }
  });

  // ---- The desktop's menu: a right-click on the empty desk, Shift+F10 or the menu key ----
  const ctx = bar.querySelector<HTMLElement>("[data-ctx]")!;
  const items = [...ctx.querySelectorAll<HTMLElement>(".ctx-item")];
  let ctxBack: HTMLElement | null = null;
  // The desk is the first screen's ground that isn't a control, a word or a picture (the window
  // keeps its own). Everywhere else the browser's own menu stays, with its translate and
  // read-aloud.
  const NOT_EMPTY =
    "a, button, input, textarea, select, label, summary, p, h1, h2, h3, h4, li, dt, dd, td, th, img, svg, figure, [data-window], [data-site-bar], [popover], [data-piece], [role]";
  const empty = (t: EventTarget | null) => t instanceof Element && !!t.closest("[data-stage], [data-opening]") && !t.closest(NOT_EMPTY);
  const openCtx = (x: number, y: number) => {
    const play = ctx.querySelector("[data-ctx-play]");
    if (play) play.textContent = player.state.playing ? "Pause" : "Play";
    const th = ctx.querySelector("[data-ctx-theme]");
    if (th) th.textContent = `Switch to ${otherTheme()}`;
    ctxBack = document.activeElement as HTMLElement | null;
    ctx.showPopover();
    const w = ctx.offsetWidth;
    const h = ctx.offsetHeight;
    const vw = document.documentElement.clientWidth;
    ctx.style.left = `${Math.round(Math.max(8, x + w > vw - 8 ? x - w : x))}px`;
    const up = y + h > innerHeight - 8;
    ctx.toggleAttribute("data-up", up);
    ctx.style.top = `${Math.round(Math.max(8, up ? y - h : y))}px`;
    items[0].focus();
  };
  document.addEventListener("contextmenu", (e) => {
    if (!empty(e.target) || String(getSelection()).trim()) return;
    e.preventDefault();
    openCtx(e.clientX, e.clientY);
  });
  document.addEventListener("keydown", (e) => {
    if (!(e.key === "ContextMenu" || (e.shiftKey && e.key === "F10"))) return;
    const a = document.activeElement;
    if (a && a !== document.body && !empty(a)) return;
    e.preventDefault();
    openCtx(innerWidth / 2 - 120, innerHeight / 2 - 80);
  });
  // Closed (Escape, a choice, a click elsewhere): the keys go back where they were.
  ctx.addEventListener("toggle", (e) => {
    if ((e as ToggleEvent).newState !== "closed") return;
    const a = document.activeElement;
    if (ctxBack?.isConnected && (!a || a === document.body || ctx.contains(a))) ctxBack.focus({ preventScroll: true });
  });
  ctx.addEventListener("click", (e) => {
    const it = (e.target as Element).closest<HTMLElement>("[data-ctx-do]");
    if (!it) return;
    const act = it.dataset.ctxDo;
    if (act === "toggle") player.toggle();
    else if (act === "next") player.next();
    else if (act === "theme") setTheme(otherTheme());
    ctx.hidePopover();
  });
  ctx.addEventListener("keydown", (e) => {
    const i = items.indexOf(document.activeElement as HTMLElement);
    const n = items.length;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      items[(i + (e.key === "ArrowDown" ? 1 : n - 1) + n) % n].focus();
    } else if (e.key === "Home" || e.key === "End") {
      e.preventDefault();
      items[e.key === "Home" ? 0 : n - 1].focus();
    } else if (e.key === "Tab") {
      e.preventDefault();
      ctx.hidePopover();
    }
  });
  addEventListener("scroll", () => ctx.matches(":popover-open") && ctx.hidePopover(), { passive: true });
}

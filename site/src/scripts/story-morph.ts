// The window resizes around the same live controls in either direction. Keep its layout
// until halfway, then reflow once. Both layouts meet at the same cover and transport.
// The frame, field and bar stretch, their contents keep their proportions.

import type { Frame, WindowController } from "../demo/window";
import { followOffset } from "../demo/follow";
import { seg } from "./story-math";

/** A hold's window: its layout size (the app's px) and where it is drawn (the pin's px). */
type Hold = { w: number; h: number; x: number; y: number; s: number };

const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const smooth = (t: number) => t * t * (3 - 2 * t);
/** How long the lyrics take, at the least, to come back once they have wrapped again. */
const LINES_MS = 110;
/** The bar's inset and height in a window this wide (replica.css: narrow under 800 px). */
const barOf = (w: number) => (w < 800 ? [8, 74] : [12, 92]);
const px = (v: number) => v.toFixed(2) + "px";

export function morpher(win: WindowController) {
  const el = win.el;
  const one = (selector: string) => el.querySelector<HTMLElement>(selector)!;
  const shell = one("[data-ghost]");
  const replica = one(".replica");
  const bar = one(".bar");
  const caption = one(".caption");
  const wash = one(".stage-wash");
  const cover = one(".np-cover");
  const title = one(".np-text");
  const lyrics = one(".lyrics");
  const list = one(".lyrics [data-lines]");
  const queue = one(".queue");
  const song = one(".bar-song");
  const transport = one(".transport");
  const play = one(".play");
  const endBar = one(".bar-end");
  const seek = one(".seek");
  const fade = [...el.querySelectorAll<HTMLElement>([
    ".app > :not(.main, .bar, .stage-wash)", ".main > :not(.stage)", ".stage > :not(.np, .back, .lyrics)",
    ".np-text", ".titlebar > :not(.caption)", ".bar-text", ".seek",
    ".transport > :not(.play-tipped, [data-act=next])", ".vol",
  ].join(","))];
  for (const n of fade) n.setAttribute("data-morph-fade", "");
  const moved = [wash, caption, cover, title, lyrics, queue, bar, song, transport, endBar, seek];
  let run: ReturnType<typeof measure> | undefined;

  const sings = () => replica.dataset.view === "lyrics" && replica.dataset.hasLyrics === "true";

  function measure(f: Frame, layoutScale: number) {
    for (const n of moved) n.style.transform = "";
    win.drive(f, layoutScale);
    replica.dispatchEvent(new Event("fp-resized"));
    const origin = el.getBoundingClientRect();
    const box = (n: HTMLElement) => {
      const r = n.getBoundingClientRect();
      return { x: (r.left - origin.left) / f.s, y: (r.top - origin.top) / f.s, w: r.width / f.s, h: r.height / f.s };
    };
    const panel = box(lyrics);
    // The queue and its selected tab just came out of display:none. They
    // fade with the resize itself, without replaying their entrance at rest.
    for (const n of [queue, ...queue.querySelectorAll(".tab-panel")])
      for (const animation of n.getAnimations()) if (animation instanceof CSSAnimation) animation.finish();
    const line = list.querySelector<HTMLElement>("[aria-current=true]")?.parentElement;
    if (run && line && panel.h && !list.hasAttribute("data-held")) {
      // The line follower measures on the next frame after a resize. Put the
      // line in its place in this one: the lyrics are on their way back.
      const top = line.offsetParent === list ? line.offsetTop : line.offsetTop - list.offsetTop;
      const y = followOffset({ top, height: line.offsetHeight }, lyrics.clientHeight, list.offsetHeight);
      list.style.transition = "none";
      list.style.transform = `translateY(${-y}px)`;
    }
    return {
      w: f.w, h: f.h, cover: box(cover), bar: box(bar), song: box(song),
      transport: box(transport), play: box(play), end: box(endBar), seek: box(seek),
      panel, font: parseFloat(getComputedStyle(lyrics).getPropertyValue("--lyric")),
      lyrics: sings(),
    };
  }

  function end() {
    if (!run) return;
    run = undefined;
    el.removeAttribute("data-morph");
    replica.style.clipPath = "";
    shell.style.cssText = "";
    bar.style.borderRadius = "";
    lyrics.style.opacity = "";
    lyrics.removeAttribute("data-faded");
    lyrics.style.maskSize = "";
    lyrics.style.clipPath = "";
    for (const n of moved) n.style.transform = "";
    for (const n of fade) n.style.opacity = "";
  }

  function frame(a: Hold, b: Hold, t: number, at?: { cx: number; cy: number }): Frame {
    const { w, h } = t < 0.5 ? a : b;
    const s = lerp(a.s, b.s, t);
    const W = lerp(a.w * a.s, b.w * b.s, t) / s;
    const H = lerp(a.h * a.s, b.h * b.s, t) / s;
    const x = at ? at.cx - W * s / 2 : lerp(a.x, b.x, t);
    const y = at ? at.cy - H * s / 2 : lerp(a.y, b.y, t);
    const f = { w, h, x, y, s, o: 1 };

    if (!run) el.dataset.morph = "";
    // (A song without lyrics, picked on the way, has the app laid out otherwise.)
    if (!run || run.w !== w || run.h !== h || run.lyrics !== sings()) {
      const again = !!run;
      run = measure(f, t < 0.5 ? a.s : b.s);
      // However late a frame, or far a leap of the scrollbar, the lines come back from nothing.
      // (Filled backwards: it may start a hair after the frame's own time, which would show them for that one frame.)
      if (again) lyrics.animate([{ opacity: 0 }, {}], { duration: LINES_MS, fill: "backwards" });
    }
    const r = run;
    const dw = W - w, dh = H - h;
    shell.style.width = px(W);
    shell.style.height = px(H);
    shell.style.setProperty("--s", s.toFixed(4));
    replica.style.clipPath = `inset(0 ${px(-dw)} ${px(-dh)} 0 round ${px(8 / s)})`;
    wash.style.transform = `scale(${W / w}, ${H / h})`;
    caption.style.transform = `translateX(${px(dw)})`;

    // The title, queue and seek line need different amounts of room in each layout.
    const u = a.w === b.w ? 0 : 1 - Math.abs(2 * t - 1);
    const opacity = (1 - smooth(seg(u, 0.08, 0.9))).toFixed(3);
    for (const n of fade) n.style.opacity = opacity;
    const bare = Number(opacity) < 0.3 ? "bare" : "";
    if (el.dataset.morph !== bare) el.dataset.morph = bare;
    const c = r.cover;
    if (c.w) {
      const size = r.lyrics ? 164 : Math.min(300, H - 280);
      const left = r.lyrics ? 30 : (W - size) / 2;
      cover.style.transform = `translate(${px((left - c.x) * u)}, ${px((70 - c.y) * u)}) scale(${lerp(1, size / c.w, u)})`;
      const beside = r.lyrics && c.w < 150;
      title.style.transform = beside ? `translateX(${px((left + size - c.x - c.w) * u)})` : `translateY(${px((70 + size - c.y - c.w) * u)})`;
    }
    // Both lyric layouts follow the sung line a third of the way down their panel: that point is
    // carried across the reflow, at the same text size. The lines are out of sight for the change
    // itself. They wrap again there, and near a song's ends, scrolled by hand or with another
    // song they aren't in the same places after it.
    const l = r.panel;
    if (r.lyrics && l.h) {
      const scale = lerp(1, 20 / r.font, u);
      const dx = (Math.max(16, W * 0.36 - 100) - l.x) * u;
      const dy = a.w === b.w ? dh / 3 : (0.44 * H - l.y - l.h / 3) * u;
      lyrics.style.transform = `translate(${px(dx)}, ${px(dy)}) scale(${scale})`;
      const height = lerp(l.h, 88 / scale, smooth(u));
      const trim = (l.h - height) / 3;
      lyrics.style.maskSize = `100% ${px(height)}`;
      lyrics.style.clipPath = `inset(${px(trim)} 0 ${px(2 * trim)})`;
      lyrics.style.opacity = (1 - smooth(seg(u, 0.6, 0.94))).toFixed(3);
      lyrics.toggleAttribute("data-faded", Number(lyrics.style.opacity) < 0.3);
    }
    // Keep the queue inside the closing right edge.
    const shrink = 0.65 * u;
    queue.style.transform = `translateX(${px(dw)}) scale(${1 - shrink})`;

    // Stretch just the bar, between its two heights and insets (replica.css). Counter-scale
    // each group about its corner and bring the play button to the centre, the song and the
    // queue to the ends.
    const [ga, ha] = barOf(a.w), [gb, hb] = barOf(b.w);
    const gap = lerp(ga, gb, t), high = lerp(ha, hb, t);
    const k = (W - 2 * gap) / r.bar.w, ky = high / r.bar.h;
    bar.style.transform = `translate(${px(gap - r.bar.x)}, ${px(H - gap - high - r.bar.y)}) scale(${k}, ${ky})`;
    bar.style.borderRadius = `${px(20 / k)} / ${px(20 / ky)}`;
    const place = (node: HTMLElement, box: typeof c, left: number) => {
      const dx = (left - gap) / k - (box.x - r.bar.x);
      const top = box.y - r.bar.y;
      const lift = node === transport ? 9 : 0;
      const dy = (node === seek ? top + high - r.bar.h : lerp(top, (high - box.h) / 2 - lift, u)) / ky - top;
      node.style.transform = `translate(${px(dx)}, ${px(dy)}) scale(${1 / k}, ${1 / ky})`;
    };
    place(song, r.song, r.song.x + gap - r.bar.x);
    place(endBar, r.end, W - gap - r.bar.w - r.bar.x + r.end.x);
    const middle = r.play.x + r.play.w / 2 - r.transport.x;
    place(transport, r.transport, lerp(r.transport.x + dw / 2, W / 2 - middle, u));
    place(seek, r.seek, r.seek.x + dw / 2);
    return f;
  }

  return { frame, end };
}

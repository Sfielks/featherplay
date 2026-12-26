// Keeps the scene to what the machine can draw. WebGL takes orders without saying how far behind it
// is: without a GPU a frame takes 100 ms and more, and a scene that goes on asking for sixty a
// second has the whole page, painted by the same process, wait seconds behind its queue. So no
// frame is asked for while the last ones are still being drawn, and a machine that can't draw
// them in time gets smaller ones. One that keeps up never meets either rule.

/** The sizes a frame is drawn at, as shares of the full one's sides. */
const SIZES = [1, 0.7, 0.5, 0.35];
/** Frames that all take longer than this (ms) are too large. */
const LATE = 45;
/** What a smaller one should take, and a larger one before it's tried again. */
const EASY = 36;
const SURE = 28;
/** So many frames in a row have to agree: one held up by something else says nothing. Where they
 *  take `HOPELESS` ms, one more than can be held up together (QUEUE) is enough, or the page would
 *  wait a second for the last. */
const AGREE = 4;
const HOPELESS = 135;
/** How long (ms) a size that was too large isn't tried again, four times longer each time: a busy
 *  moment is over soon, and a slow machine's picture settles. */
const HOLD = 2000;
/** A picture that stays is worth a full frame of up to so long (ms). */
const STILL = 400;
/** No frame is asked for behind so many, or behind one that has taken this long already (ms). A screen of
 *  144 or 240 frames a second has more of them on their way at once: `most`, while the first is this young (ms). */
const QUEUE = { frames: 2, ms: 50, most: 4, young: 14 };

/** Fewer pictures than this in so many ms of moving is a slow spell. Two within so many ms, or one
 *  twice as long, and the scene is more than the machine can draw at any size. */
const SLOW = { frames: 15, in: 1500, twice: 10_000 };

export type Pace = {
  /** The share of the full size to draw at. */
  readonly size: number;
  /** Whether the machine draws the full size in time, as far as its last frames say. One that takes a second a
   *  frame has a whole move over in two, too few to change the size: they say enough for this. (One alone doesn't:
   *  the first has the browser's own preparations in it.) */
  quick(now: number): boolean;
  /** Whether a frame is still being drawn. */
  readonly busy: boolean;
  /** Whether the machine is ready for another frame. */
  free(now: number): boolean;
  /** Whether to draw the picture once more at full size now that it stays: it was drawn smaller, and
   *  the machine can take the one frame. */
  readonly sharpen: boolean;
  /** A frame was asked for; `finished` says when it has been drawn. One at another size than `size`
   *  (`counts` false) says nothing about it. */
  asked(now: number, finished: () => boolean, counts?: boolean): void;
  /** Looks at what has been drawn since. */
  look(now: number): void;
  /** Once a tick while something moves: whether the picture is as it should be by now. True when the
   *  scene has been too slow for too long. */
  tick(now: number, shown: boolean): boolean;
  /** Nothing moves any more. */
  rest(): void;
  /** Forgets the frames under way: the GPU dropped them. */
  forget(): void;
};

export function createPace(): Pace {
  let at = 0;
  let waiting: { since: number; finished: () => boolean; counts: boolean }[] = [];
  /** When the last frame was seen finished: the next one began no sooner. */
  let done = -Infinity;
  let took: number[] = [];
  /** What a frame of the full size would take, by the last ones. */
  let whole = Infinity;
  /** When each size may be tried again, and how long it was kept from that the last time. */
  const next = SIZES.map(() => ({ at: 0, hold: HOLD / 4 }));
  let run = { frames: 0, ms: 0 };
  let last = 0;
  let slow = -Infinity;

  function resize(to: number) {
    at = to;
    took = [];
  }
  /** The quickest of the last few says what a frame takes; the others were held up. */
  function judge(now: number) {
    const best = Math.min(...took);
    if (took.length < (best > HOPELESS ? QUEUE.frames + 1 : AGREE)) return;
    whole = best / SIZES[at] ** 2;
    const as = (i: number) => best * (SIZES[i] / SIZES[at]) ** 2;
    if (best > LATE && at < SIZES.length - 1) {
      const hold = next[at].hold * 4;
      next[at] = { at: now + hold, hold };
      const fits = SIZES.findIndex((_, i) => i > at && as(i) < EASY);
      resize(fits < 0 ? SIZES.length - 1 : fits);
      // The smaller size has to show for itself whether it's too slow.
      run = { frames: 0, ms: 0 };
    } else if (at && now > next[at - 1].at && as(at - 1) < SURE) resize(at - 1);
  }

  return {
    get size() {
      return SIZES[at];
    },
    quick(now) {
      // (Asked as a move ends, before that frame's own look.)
      this.look(now);
      // One still being drawn has taken at least this long.
      const all = waiting.length ? [...took, now - waiting[0].since] : took;
      return !at && (all.length < 2 || Math.min(...all) <= LATE);
    },
    get busy() {
      return waiting.length > 0;
    },
    free(now) {
      const age = waiting.length ? now - waiting[0].since : 0;
      // Allow the deeper 120/240 Hz pipeline only when full-size frames are actually finishing fast;
      // a slow GPU stays bounded to QUEUE.frames even on a high-refresh screen.
      const fast = at === 0 && took.length > 0 && Math.min(...took) < QUEUE.young;
      return (waiting.length < QUEUE.frames && age < QUEUE.ms) || (fast && waiting.length < QUEUE.most && age < QUEUE.young);
    },
    get sharpen() {
      return at > 0 && whole < STILL;
    },
    asked(now, finished, counts = true) {
      waiting.push({ since: now, finished, counts });
    },
    look(now) {
      let n = 0;
      let start = done;
      let count = 0;
      while (waiting.length && waiting[0].finished()) {
        const { since, counts } = waiting.shift()!;
        if (!n) start = Math.max(done, since);
        n++;
        if (counts) count++;
      }
      if (!n) return;
      done = now;
      if (count) {
        const each = (now - start) / n;
        for (let i = 0; i < count; i++) took = [...took, each].slice(-AGREE);
        judge(now);
      }
    },
    tick(now, shown) {
      if (!last || run.ms > SLOW.in) run = { frames: 0, ms: 0 };
      // (One long wait, another tab's say, counts for no more than a part of it.)
      else run = { frames: run.frames + Number(shown), ms: run.ms + Math.min(1000, now - last) };
      last = now;
      if (run.ms <= SLOW.in || run.frames >= SLOW.frames) return false;
      const again = now - slow < SLOW.twice;
      slow = now - run.ms;
      return again;
    },
    rest() {
      last = 0;
    },
    forget() {
      waiting = [];
      took = [];
    },
  };
}

// The wheel's ease, shared with the lyrics that move by hand (src/demo/follow.ts): a mouse
// wheel's notch eases in over a few frames (a short exponential ease, most of the way in about
// 400 ms); a trackpad's fine pixel deltas, already smooth, are left as they come.

/** How long the ease takes to cover 63 % of the way (about a 0.12 lerp a frame at 60 Hz). */
export const TAU_MS = 130;
/** How long after a fine delta to keep recognizing a trackpad's stream. */
export const FINE_HOLD_MS = 300;

/** Whether this wheel event is a mouse wheel's notch (not a trackpad's continuous stream). */
export function isNotch(e: Pick<WheelEvent, "deltaX" | "deltaY" | "deltaMode"> & { wheelDeltaY?: number }): boolean {
  if (e.deltaX !== 0 || e.deltaY === 0) return false;
  if (e.deltaMode !== 0) return true; // lines or pages: a wheel
  // Pixels: a notch is a large whole step (about 100 px), and the legacy wheelDelta is a
  // multiple of the OS's 120 a notch; a trackpad sends small, uneven deltas.
  return Math.abs(e.deltaY) >= 40 && (e.wheelDeltaY === undefined || e.wheelDeltaY % 120 === 0);
}

// ---- A pinned scene (the opening's journey, the app's story): one turn of the wheel, one whole move ----
let fine = -Infinity;
/** Which way this event turns a mouse's wheel over a pinned scene (1 down, -1 up), or 0 where it is the page's
 *  own: a trackpad's stream (its large steps too), a zoom, a scroll to the side. */
export function turnOf(e: WheelEvent): number {
  if (e.defaultPrevented || !e.cancelable || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return 0;
  // (Asked for first: Firefox tells a wheel's lines only then, and pixels otherwise.)
  const mode = e.deltaMode;
  // A wheel set to one line can still report a whole 120. A trackpad reports three times its pixels.
  const pixels = Math.abs(e.deltaY);
  const legacy = (e as WheelEvent & { wheelDeltaY?: number }).wheelDeltaY ?? 0;
  const whole = legacy && legacy % 120 === 0 && Math.abs(legacy) !== 3 * pixels;
  // Chromium scales both deltas on zoom. Require the 100 px step and its matching, rounded 120.
  const scaled = Math.abs(pixels * (e.view?.devicePixelRatio ?? 1) - 100) < 0.1 && legacy === -Math.round(1.2 * e.deltaY);
  const small = pixels <= 45 && (pixels < 20 || (!whole && !scaled));
  if (e.deltaX || !e.deltaY || (!mode && (small || e.timeStamp - fine < FINE_HOLD_MS))) {
    fine = e.timeStamp;
    return 0;
  }
  return Math.sign(e.deltaY);
}

/** A wheel's first notch, a second turn after a pause, or another step while still
 *  turning steadily. Zero consumes the rest of a flick, undefined lets the page scroll. */
function gestures() {
  let last = -Infinity, began = last, direction = 0, shortest = Infinity, peak = 0;
  // As a held key repeats: a long wait first (a hard flick can last half a second), then quicker.
  let fling = false, previous = 0, repeat = 600;
  return (e: WheelEvent) => {
    const notch = turnOf(e);
    const size = Math.abs(e.deltaY);
    if (!size || Math.abs(e.deltaX) > size / 4) return;
    const now = e.timeStamp;
    const gap = now - last;
    const way = Math.sign(e.deltaY);
    // Finger input arrives in a much denser stream than a wheel's, so a
    // shorter pause separates two swipes.
    const fresh = direction !== way || gap >= (fling ? 100 : 225);
    // A high-resolution wheel can send a notch in equal fractions of
    // 120. Require two matching pulses before taking small deltas.
    const legacy = (e as WheelEvent & { wheelDeltaY?: number }).wheelDeltaY;
    const pulse = legacy && 120 % legacy === 0 && Math.abs(legacy + e.deltaY * 1.2) < 0.01 && size === previous;
    previous = size;
    last = now;
    direction = way;
    if (fresh) {
      shortest = Infinity;
      peak = 0;
      fling = false;
      repeat = 600;
    }
    // A trackpad starts under the fingers. Only take over on a fast sweep.
    // Once taken, its shrinking deltas belong to the same sweep.
    if (!notch && !fling) {
      // Roughly 3 px/ms at 60 or 120 Hz. Keep tiny deltas native even
      // when the browser delivers several with the same timestamp.
      const fast = size >= Math.min(55, Math.max(24, gap * 3));
      if (gap > 70 || (!fast && (fresh || (!pulse && peak < 55)))) return;
      fling = true;
      if (!peak) {
        began = now;
        peak = size;
        return way;
      }
    }
    if (!fresh && gap > 4) shortest = Math.min(shortest, gap);
    peak = Math.max(peak, size);
    // A free wheel coasts with wider and wider gaps. A trackpad's inertia
    // decays in pixels instead. Neither is another request.
    const coasting = gap > Math.max(32, shortest * 1.65) || (fling && size < peak * 0.8);
    if (!fresh && (now - began < repeat || coasting)) return 0;
    if (!fresh) repeat = 280;
    began = now;
    return way;
  };
}

type Pin = {
  move(way: number, quick: boolean, delta: number): boolean;
  hurry(): void;
  stop(): void;
};

/** One wheel for both pins. The running move owns the input up to and including
 *  its last frame, even when the page is already at the *next* pin. */
export function wheelSteps(...pins: Pin[]) {
  let read = gestures();
  let active: Pin | undefined;
  let direction = 0;
  let waiting = 0;

  function cancel(pin = active) {
    if (pin !== active) return;
    active?.stop();
    active = undefined;
    direction = waiting = 0;
    read = gestures();
  }
  function start(way: number, quick: boolean, delta: number) {
    direction = way;
    active = pins.find((pin) => pin.move(way, quick, delta));
    if (!active) cancel();
    return !!active;
  }
  function turn(e: WheelEvent) {
    if (e.defaultPrevented || !e.cancelable || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return false;
    const way = read(e);
    if (way === undefined) {
      // Keep reading this fine stream in case it turns into a fling.
      active?.stop();
      active = undefined;
      direction = waiting = 0;
      return false;
    }
    if (!way) return !!direction;
    const delta = e.deltaY * (e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? innerHeight : 1);
    if (!active) return start(way, false, delta);
    if (way !== direction) {
      waiting = 0;
      direction = way;
      if (!active.move(way, false, delta)) {
        cancel();
        return start(way, false, delta);
      }
    } else if (!waiting) {
      waiting = delta;
      active.hurry();
    }
    return true;
  }
  function wheel(e: WheelEvent) {
    // The tray can open under the pointer. Leave it the wheel if the list scrolls.
    const over = (e.target as Element).closest("dialog, [data-fly], [data-active]");
    if (over && (!over.hasAttribute("data-story") || over.scrollHeight > over.clientHeight)) return;
    // Held still behind a sheet, the page takes no steps either. (For a frame after one opens the
    // wheel can still come to what was under the pointer.)
    if (getComputedStyle(document.documentElement).overflowY === "hidden") return;
    if (turn(e)) e.preventDefault();
  }
  function bind(pin: Pin, ...els: (HTMLElement | null)[]) {
    if (!pins.length) {
      for (const type of ["anchorjump", "popstate", "touchstart"]) addEventListener(type, () => cancel(), { passive: true });
      addEventListener("keydown", (e) => /^( |Tab|Page|Home|End|Arrow)/.test(e.key) && cancel());
      addEventListener("pointerdown", (e) => (e.button || e.pointerType === "touch" || (e.target as Element).closest("a")) && cancel());
    }
    pins.push(pin);
    for (const el of els) el?.addEventListener("wheel", wheel, { passive: false, capture: true });
  }
  function finish(pin: Pin) {
    if (active !== pin) return;
    active = undefined;
    const delta = waiting;
    waiting = 0;
    // A separate turn during the move into the tray goes on down the page.
    if (delta && !start(direction, true, delta)) scrollBy({ top: delta, behavior: "instant" });
  }
  return { bind, cancel, finish, turn };
}

export const sceneWheel = wheelSteps();

/** The next of a scene's resting places from `base` (where the page is, or is on its way to). None past its last
 *  one, or further than a turn outside it: there the page scrolls by itself. */
export function nextPlace(places: number[], base: number, way: number): number | undefined {
  if (base < places[0] - 120 || base > places[places.length - 1] + 120) return undefined;
  return way > 0 ? places.find((p) => p > base + 1) : places.findLast((p) => p < base - 1);
}
/** How long (ms) the glide between two places takes: each way's share of its own time (`legs`), quicker over
 *  several. */
export function turnTime(places: number[], legs: number[], from: number, to: number): number {
  const [low, high] = from < to ? [from, to] : [to, from];
  const ms = legs.reduce((sum, leg, i) => sum + (leg * Math.max(0, Math.min(high, places[i + 1]) - Math.max(low, places[i]))) / (places[i + 1] - places[i]), 0);
  return Math.max(350, Math.min(ms, 1300 + 0.4 * ms));
}
/** Its curve. The scenes ease every move themselves: this only takes the edges off (`by` 1 where the page itself is
 *  what moves). */
export const easeTurn = (u: number, by = 0.4) => u + (u * u * (3 - 2 * u) - u) * by;

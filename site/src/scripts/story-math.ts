// The page picks a picture. Only the clock below moves the window between pictures.
const STEP = 360;
export const RESTS = [0, STEP, STEP * 2, STEP * 3];
export const LEN = RESTS[3];
export const MOVE_MS = 780;

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
export const seg = (v: number, a: number, b: number) => clamp((v - a) / (b - a), 0, 1);

/** Cross the halfway mark by 18 px before changing pictures, either way. */
export function pictureAt(y: number, current?: number): number {
  const margin = current === undefined ? 0 : Math.sign(current * STEP - y) * 18;
  return clamp(Math.round((y + margin) / STEP), 0, 3);
}

/** Time in pictures. Speed up on a long pass and brake through a reversal.
 *  Show each end exactly once, even if a frame came late. */
export function storyClock(start: number) {
  let time = start;
  let speed = 0;
  let quick = false;
  return (target: number, elapsed: number, hurry = false) => {
    if (time === target) return target;
    quick ||= Math.abs(target - time) > 1;
    const dt = Math.min(40, elapsed);
    const want = Math.sign(target - time) / (quick ? 340 : hurry ? 480 : MOVE_MS);
    if (Number.isInteger(time)) speed = want;
    // Brake from normal speed to a stop in 32 ms.
    const change = dt / (32 * MOVE_MS);
    const next = speed + clamp(want - speed, -change, change);
    const step = (speed + next) * dt / 2;
    speed = next;
    time = step > 0 ? Math.min(time + step, Math.floor(time) + 1) : Math.max(time + step, Math.ceil(time) - 1);
    if (Math.abs(time - Math.round(time)) < 1e-8) time = Math.round(time);
    if (time === target) quick = false;
    const t = time - Math.floor(time);
    return Math.floor(time) + clamp(t * t * t * (10 + t * (6 * t - 15)), 0, 1);
  };
}

/** The first screen, whole, narrow and in the tray are 0, 1, 2 and 3. */
export function phases(p: number) {
  return { a: seg(p, 0, 1), b: seg(p, 1, 2), c: seg(p, 2, 3) };
}

export const captionOpacity = (i: number, p: number) => seg(Math.abs(p - (i + 1)), 0.2, 0);
export const wordsGone = (p: number) => seg(p, 0, 0.4);

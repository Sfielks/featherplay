import { describe, expect, it } from "vitest";
import { createPace } from "../../src/scene/pace";

/** A page at `hz` with a picture to draw on every tick, over a machine that draws one after the
 *  other, each in `cost(ms so far)` ms at full size (and less at a smaller one), plus optional
 *  fixed `latency` ms before its fence is seen finished. */
function drive(cost: (now: number) => number, seconds: number, hz = 60, latency = 0) {
  const pace = createPace();
  const ends: number[] = [];
  const sizes = [pace.size];
  let drawn = 0;
  let behind = 0;
  let gaveUp = 0;
  let time = 0;
  const tick = hz === 60 ? 16 : 1000 / hz;
  let nextTick = 0;
  let nextLook = 0;
  for (let now = 0; now < seconds * 1000 && !gaveUp; ) {
    time = now;
    const isTick = now >= nextTick - 1e-6;
    if (pace.size < 1 || isTick) pace.look(now);
    if (isTick) {
      const free = pace.free(now);
      if (free) {
        const end = Math.max(now, ends.at(-1) ?? 0) + cost(now) * pace.size ** 2;
        const seen = end + latency;
        ends.push(end);
        pace.asked(now, () => time >= seen);
        drawn++;
      }
      behind = Math.max(behind, ends.filter((end) => end > now).length);
      if (pace.size !== sizes.at(-1)) sizes.push(pace.size);
      if (pace.tick(now, free)) gaveUp = now;
      nextTick += tick;
    }
    if (now >= nextLook - 1e-6) nextLook += 2;
    now = Math.min(nextTick, nextLook);
  }
  return { sizes, drawn: drawn / seconds, behind, gaveUp };
}

describe("the scene's pace", () => {
  it("leaves a machine that keeps up alone: every picture, at full size", () => {
    for (const ms of [1, 8, 14]) expect(drive(() => ms, 20), `${ms} ms`).toMatchObject({ sizes: [1], drawn: 62.5, gaveUp: 0 });
    // And one that draws some 30 a second.
    expect(drive(() => 30, 20)).toMatchObject({ sizes: [1], gaveUp: 0 });
  });

  it("isn't misled by a few frames that something else held up", () => {
    expect(drive((now) => (now % 3000 < 40 ? 200 : 5), 20)).toMatchObject({ sizes: [1], gaveUp: 0 });
  });

  it("goes back to full size after a busy moment", () => {
    const { sizes, gaveUp } = drive((now) => (now > 2000 && now < 3500 ? 160 : 5), 20);
    expect(Math.min(...sizes)).toBeLessThan(1);
    expect(sizes.at(-1)).toBe(1);
    expect(gaveUp).toBe(0);
  });

  it("gives a slow machine smaller pictures, never a queue, and settles on a size", () => {
    for (const ms of [60, 100, 150, 280]) {
      const { sizes, drawn, behind, gaveUp } = drive(() => ms, 30);
      expect(sizes.at(-1), `${ms} ms`).toBeLessThan(1);
      expect(sizes.length, `${ms} ms: ${sizes}`).toBeLessThan(8);
      expect(behind, `${ms} ms`).toBeLessThanOrEqual(2);
      expect(drawn, `${ms} ms`).toBeGreaterThan(20);
      expect(gaveUp, `${ms} ms`).toBe(0);
    }
  });

  it("has a picture that stays drawn at full size where the moving ones aren't, unless that one frame is too much", () => {
    /** After some seconds of frames that take so long at full size. */
    const after = (ms: number) => {
      const pace = createPace();
      for (let now = 0, end = 0; now < 5000; now = end) {
        end = now + ms * pace.size ** 2;
        pace.asked(now, () => true);
        pace.look(end);
      }
      return { smaller: pace.size < 1, sharpen: pace.sharpen };
    };
    expect(after(10)).toEqual({ smaller: false, sharpen: false });
    expect(after(200)).toEqual({ smaller: true, sharpen: true });
    expect(after(900)).toEqual({ smaller: true, sharpen: false });
    // That one says nothing about the size of the others.
    const pace = createPace();
    for (let i = 0; i < 8; i++) pace.asked(i * 500, () => true, false), pace.look(i * 500 + 200);
    expect(pace.size).toBe(1);
  });

  it("calls a machine quick only while its frames come in time, however few there are", () => {
    /** After frames that took so long, one after the other. */
    const after = (...ms: number[]) => {
      const pace = createPace();
      let now = 0;
      for (const m of ms) pace.asked(now, () => true), pace.look((now += m));
      return { quick: pace.quick(now), size: pace.size };
    };
    // A whole move of one that needs a second and more: two frames, too few to change the size.
    expect(after(300, 1600)).toEqual({ quick: false, size: 1 });
    expect(after(80, 80, 80, 80).quick).toBe(false);
    // Nothing drawn yet, or just the first, which takes any machine longer.
    expect(after().quick).toBe(true);
    expect(after(300).quick).toBe(true);
    expect(after(300, 12).quick).toBe(true);
    expect(after(8, 8, 200, 8).quick).toBe(true);
    // Asked before anyone has looked at the last one: done by now, or still being drawn.
    for (const done of [true, false])
      for (const [ms, quick] of [[16, true], [1600, false]] as const) {
        const pace = createPace();
        pace.asked(0, () => true), pace.look(300);
        pace.asked(3000, () => done);
        expect(pace.quick(3000 + ms), `${ms} ms, ${done ? "done" : "still drawn"}`).toBe(quick);
      }
  });

  it("says when even the smallest are too much, within some seconds", () => {
    const { gaveUp } = drive(() => 1500, 30);
    expect(gaveUp).toBeGreaterThan(0);
    expect(gaveUp).toBeLessThan(9000);
    const never = createPace();
    never.asked(0, () => false);
    let over = 0;
    for (let now = 0; now < 10_000 && !over; now += 16) if (never.tick(now, never.free(now))) over = now;
    expect(over).toBeGreaterThan(2900);
    expect(over).toBeLessThan(3300);
  });

  it("judges 120 Hz and 240 Hz screens rightly: full size when fast, bounded queue when slow", () => {
    for (const hz of [120, 240]) {
      // Fast GPU (0.8 ms) even with 10 ms fence round-trip stays full size at full refresh rate.
      const fast = drive(() => 0.8, 10, hz, 10);
      expect(fast.sizes, `${hz} Hz fast`).toEqual([1]);
      expect(fast.drawn, `${hz} Hz fast fps`).toBeGreaterThan(hz * 0.95);
      expect(fast.gaveUp, `${hz} Hz fast`).toBe(0);

      // Medium GPU (12 ms, ~83 fps) stays at full size and never gives up.
      const mid = drive(() => 12, 10, hz);
      expect(mid.sizes, `${hz} Hz mid`).toEqual([1]);
      expect(mid.gaveUp, `${hz} Hz mid`).toBe(0);

      // Slow GPU (60 ms, 150 ms) lowers size and keeps queue bounded to <= 2 frames.
      for (const ms of [60, 150]) {
        const slow = drive(() => ms, 20, hz);
        expect(slow.sizes.at(-1), `${hz} Hz ${ms} ms`).toBeLessThan(1);
        expect(slow.behind, `${hz} Hz ${ms} ms`).toBeLessThanOrEqual(2);
        expect(slow.gaveUp, `${hz} Hz ${ms} ms`).toBe(0);
      }
    }
  });

  it("still lowers size when two slow frames finish in the same look()", () => {
    const pace = createPace();
    for (let i = 0; i < 4; i++) {
      const t0 = i * 120;
      pace.asked(t0, () => true);
      pace.asked(t0 + 4, () => true);
      // Both 60 ms frames reported together at t0 + 120: average is 60 ms, not [120, 0].
      pace.look(t0 + 120);
    }
    expect(pace.size).toBeLessThan(1);
  });
});

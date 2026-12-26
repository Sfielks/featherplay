import { describe, expect, it } from "vitest";
import { LEN, MOVE_MS, RESTS, captionOpacity, phases, pictureAt, storyClock, wordsGone } from "../../src/scripts/story-math";
import { bezier } from "../../src/demo/ease";
import { nextPlace, turnTime } from "../../src/scripts/smooth";

describe("choosing a picture", () => {
  it("uses the nearest picture on load and stays at the ends outside the pin", () => {
    expect(pictureAt(-50)).toBe(0);
    expect(pictureAt(LEN + 50)).toBe(3);
    for (const [i, y] of RESTS.entries()) {
      expect(pictureAt(y)).toBe(i);
      if (i) {
        expect(y - RESTS[i - 1]).toBeGreaterThanOrEqual(300);
        expect(y - RESTS[i - 1]).toBeLessThanOrEqual(400);
      }
    }
  });

  it("holds the choice through small movements either way around the halfway mark", () => {
    for (const i of [0, 1, 2]) {
      const mid = (RESTS[i] + RESTS[i + 1]) / 2;
      expect(pictureAt(mid + 10, i)).toBe(i);
      expect(pictureAt(mid + 20, i)).toBe(i + 1);
      expect(pictureAt(mid - 10, i + 1)).toBe(i + 1);
      expect(pictureAt(mid - 20, i + 1)).toBe(i);
    }
  });
});

describe("the picture's clock", () => {
  it("passes the intermediate pictures in order and speeds up over several", () => {
    for (const dt of [8, 16, 32]) {
      const tick = storyClock(0);
      let p = 0;
      for (const target of [3, 0]) {
        const seen = new Set<number>();
        for (let ms = 0; ms < 2 * MOVE_MS && p !== target; ms += dt) {
          const next = tick(target, dt);
          expect(Math.abs(next - target)).toBeLessThan(Math.abs(p - target));
          p = next;
          if (Number.isInteger(p)) seen.add(p);
        }
        expect([...seen]).toEqual(target ? [1, 2, 3] : [2, 1, 0]);
      }
    }
  });

  it("takes one move to arrive and stops there, even after a late frame", () => {
    const tick = storyClock(1);
    let p = 1;
    for (let ms = 0; ms < MOVE_MS - 8; ms += 8) {
      const next = tick(2, 8);
      expect(next).toBeGreaterThan(p);
      expect(next).toBeLessThan(2);
      p = next;
    }
    expect(tick(2, 150)).toBe(2);
    expect(tick(2, 8)).toBe(2);
  });

  it("brakes before reversing without a jump in speed or position", () => {
    const tick = storyClock(1);
    for (let i = 0; i < 45; i++) tick(2, 8);
    const before = tick(2, 1);
    const at = tick(2, 1);
    expect(tick(1, 1) - at).toBeCloseTo(at - before, 4);
    for (let i = 0; i < 15; i++) tick(1, 8);
    expect(tick(1, 8)).toBeLessThan(at);
    for (let i = 0; i < 60; i++) tick(1, 8);
    expect(tick(1, 8)).toBe(1);
  });

  it("finishes each phase and shows only its own words at rest", () => {
    for (const i of [0, 1, 2, 3]) {
      expect(phases(i)).toEqual({ a: Number(i >= 1), b: Number(i >= 2), c: Number(i === 3) });
      expect(wordsGone(i)).toBe(Number(i > 0));
      for (const j of [0, 1, 2]) expect(captionOpacity(j, i)).toBe(Number(i === j + 1));
    }
  });
});

describe("the motion curves", () => {
  it("run from 0 to 1 through their middle", () => {
    const e = bezier(0.37, 0, 0.63, 1);
    expect(e(0)).toBe(0);
    expect(e(1)).toBe(1);
    expect(e(0.5)).toBeCloseTo(0.5, 3);
    expect(e(0.25)).toBeLessThan(0.25);
  });
});

describe("a turn of the wheel over a pinned scene", () => {
  const places = [100, 300, 700];
  it("goes to the next place from wherever the page is, or is on its way to, and leaves the rest to the page", () => {
    expect(nextPlace(places, 100, 1)).toBe(300);
    expect(nextPlace(places, 450, 1)).toBe(700);
    expect(nextPlace(places, 450, -1)).toBe(300);
    expect(nextPlace(places, 300, -1)).toBe(100);
    expect(nextPlace(places, 700, 1)).toBeUndefined();
    expect(nextPlace(places, 100, -1)).toBeUndefined();
    // From just outside it stops at the nearest end first; from further off the page scrolls.
    expect(nextPlace(places, 40, 1)).toBe(100);
    expect(nextPlace(places, 760, -1)).toBe(700);
    expect(nextPlace(places, 900, -1)).toBeUndefined();
  });
  it("takes each way's own time, a part of it for a part of the way, and less for several at once", () => {
    const legs = [1000, 2000];
    expect(turnTime(places, legs, 100, 300)).toBe(1000);
    expect(turnTime(places, legs, 700, 300)).toBe(2000);
    expect(turnTime(places, legs, 500, 700)).toBe(1000);
    expect(turnTime(places, legs, 100, 700)).toBe(2500);
    expect(turnTime(places, legs, 40, 100)).toBe(350);
  });
});

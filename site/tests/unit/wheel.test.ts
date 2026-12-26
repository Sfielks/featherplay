import { describe, expect, it } from "vitest";
import { turnOf, wheelSteps } from "../../src/scripts/smooth";

let now = 0;
/** One event, `after` ms from the one before it. */
const turn = (deltaY: number, wheelDeltaY: number | undefined, after = 1000, deltaMode = 0, devicePixelRatio = 1) =>
  turnOf({ cancelable: true, deltaX: 0, deltaY, deltaMode, wheelDeltaY, view: { devicePixelRatio }, timeStamp: (now += after) } as unknown as WheelEvent);

describe("a mouse's notch over a pinned scene, told from a trackpad", () => {
  it("takes a notch, down and up, in pixels or lines", () => {
    expect(turn(100, -120)).toBe(1);
    expect(turn(-100, 120)).toBe(-1);
    expect(turn(3, undefined, 1000, 1)).toBe(1);
  });
  it("takes a small one: a zoomed page, or a wheel set to one line", () => {
    expect(turn(33.333, -120)).toBe(1);
    expect(turn(-25, 120)).toBe(-1);
    expect(turn(20, -240)).toBe(1);
  });
  it("takes a notch when the browser scales both deltas, unless a fine stream is underway", () => {
    for (const [zoom, pixels, legacy] of [[2.25, 44.44444, -53], [2.5, 40, -48], [3, 33.333332, -40], [4, 25, -30]]) {
      expect(turn(pixels, legacy)).toBe(0);
      expect(turn(pixels, legacy, 1000, 0, zoom)).toBe(1);
      expect(turn(-pixels, -legacy, 1000, 0, zoom)).toBe(-1);
      expect(turn(pixels, -3 * pixels, 1000, 0, zoom)).toBe(0);
      expect(turn(pixels, legacy, 16, 0, zoom)).toBe(0);
    }
  });
  it("leaves a trackpad's stream alone, its large steps too, and one of a whole 120", () => {
    expect(turn(9, -27)).toBe(0);
    expect(turn(40, -120)).toBe(0);
    expect(turn(120, -360, 16)).toBe(0);
    expect(turn(26.7, -120, 16)).toBe(0);
    expect(turn(12, undefined)).toBe(0);
  });
  it("leaves a very small one alone though it says a whole 120, and what follows it", () => {
    expect(turn(9, -120)).toBe(0);
    expect(turn(33.333, -120, 16)).toBe(0);
  });
  it("keeps a fine stream through a delayed event, then accepts a fresh notch", () => {
    expect(turn(9, -120)).toBe(0);
    expect(turn(24, -120, 61)).toBe(0);
    expect(turn(52, -120, 173)).toBe(0);
    expect(turn(84, -120, 63)).toBe(0);
    expect(turn(100, -120, 320)).toBe(1);
  });
});

describe("one gesture across the pinned scenes", () => {
  function replay() {
    const moves: number[] = [];
    const pin = {
      move(way: number) {
        moves.push(way);
        return true;
      },
      hurry() {},
      stop() {},
    };
    const wheel = wheelSteps(pin);
    const start = (now += 5000);
    const send = (ms: number, deltaY = 100, deltaMode = 0, wheelDeltaY = -deltaY * 1.2) =>
      wheel.turn({ cancelable: true, deltaX: 0, deltaY, deltaMode, wheelDeltaY, timeStamp: start + ms } as unknown as WheelEvent);
    return { moves, send, land: () => wheel.finish(pin) };
  }

  it("counts a flick once, including lines, several lines and fractions of a notch", () => {
    for (const [pixels, mode] of [[100, 0], [300, 0], [3, 1], [12.5, 0]]) {
      const { send, land, moves } = replay();
      for (const t of [0, 38, 75, 113, 150]) expect(send(t, pixels, mode)).toBe(t > 0 || pixels !== 12.5);
      land();
      expect(moves).toEqual([1]);
    }
  });

  it("counts a long, hard flick once", () => {
    for (const [notches, ms] of [[7, 340], [8, 420], [10, 560]]) {
      const { send, land, moves } = replay();
      for (let i = 0; i < notches; i++) send((i * ms) / (notches - 1));
      land();
      expect(moves).toEqual([1]);
    }
  });

  it("takes separate turns without waiting for the current move to end", () => {
    const { moves, send, land } = replay();
    send(0);
    send(300);
    expect(moves).toEqual([1]);
    land();
    send(900);
    land();
    expect(moves).toEqual([1, 1, 1]);
  });

  it("keeps one waiting turn during a spin and replaces it on reversal", () => {
    const { moves, send, land } = replay();
    for (let i = 0; i < 15; i++) {
      send(Math.round(i * 2000 / 14));
      if ([5, 9, 13].includes(i)) land();
    }
    expect(moves).toEqual([1, 1, 1, 1]);
    // Nothing plays on once the hand has stopped.
    land();
    expect(moves).toEqual([1, 1, 1, 1]);
    send(3000);
    send(3300);
    send(3350, -100);
    send(3400, -100);
    land();
    expect(moves.slice(4)).toEqual([1, -1]);
  });

  it("leaves slow pixels alone, takes a fast sweep once and lets a free wheel coast", () => {
    const pad = replay();
    for (let i = 0; i < 10; i++) expect(pad.send(i * 16, 12, 0, -36)).toBe(false);
    const sweep = [5, 14, 24, 32, 55, 78, 134, 178, 192, 185, 173, 152, 125, 94, 83, 60, 44, 31, 20, 16, 12, 9, 7, 5, 3, 2, 1];
    sweep.forEach((dy, i) => expect(pad.send(600 + i * 16, dy, 0, -3 * dy)).toBe(i >= 4));
    pad.land();
    expect(pad.moves).toEqual([1]);
    const dense = replay();
    for (let i = 0; i < 30; i++) expect(dense.send(i * 8, 30, 0, -90)).toBe(i > 0);
    dense.land();
    expect(dense.moves).toEqual([1]);
    const wheel = replay();
    for (const t of [0, 19, 38, 57, 76, 95, 115, 134, 153, 172, 191, 210, 245, 280, 326, 390, 464, 570, 702, 873, 1088]) wheel.send(t);
    wheel.land();
    expect(wheel.moves).toEqual([1]);
  });
});

// The one camera of the journey: from the editor, down to its tray, through the icon and in
// among its pixels, as a function of the progress alone. No canvas here, so the page can ask
// where things are and the tests can check the framing.

import { ease, mix, stops } from "./path";

export { clamp, ease, mix, stops } from "./path";

export type Vec3 = [number, number, number];

/** The camera's own ease between two stops: a softer leave and landing than `ease`. */
function travel(a: number, b: number, t: number) {
  const u = ease(a, b, t);
  return u + 0.29 * u * (1 - u) * (1 - 2 * u);
}

/** How far the scroll is ahead of the legs, in the journey's own measure: nothing at every stop, and
 *  between a landing and the next leave as much as was scrolled. */
const ahead = (t: number, legs: number[]) => legs.reduce((left, leg, i) => left - (stops[i + 1] - stops[i]) * leg, t);
/** So the camera never stands still. Through a stop, where its legs have landed, it goes on closing in
 *  and coming round at this slow pace (the frame's width in its logarithm, and degrees, over the whole
 *  journey), and every turn of a wheel moves the picture while the stop's words stay where they are.
 *  At the stop itself it is exactly where its legs put it. */
const CLOSER = 1;
const ROUND = 32;

/** The scene's unit is the enlarged icon's; the screen it sits on is this much smaller (screen.ts has the same). */
const scale = 1.86 / 0.064;
const radians = Math.PI / 180;

export type Pose = {
  right: Vec3;
  up: Vec3;
  back: Vec3;
  eye: Vec3;
  /** The icon's place in the frame, from the bottom left, in parts of the frame. */
  origin: [number, number];
  focus: number;
  lens: number;
  /** How far along each leg is, 0 to 1: down to the tray, up to the icon, in among the pixels,
   *  out to the landing. */
  approach: number;
  dive: number;
  inside: number;
  land: number;
  /** 0 on a wide frame to 1 on a portrait one. */
  phone: number;
};

/** The camera at progress `t` for a frame of `w` by `h`. The lens is shifted towards the icon
 *  rather than cut from one set to another, so every move runs back the way it came. */
export function camera(t: number, w: number, h: number): Pose {
  const approach = travel(0.009, 0.293, t);
  const dive = travel(0.332, 0.585, t);
  const inside = travel(0.637, 0.839, t);
  const land = travel(0.872, 0.968, t);
  const on = ahead(t, [approach, dive, inside, land]);
  const aspect = w / h;
  const phone = 1 - ease(0.68, 1.28, aspect);
  // The opening is one picture in every frame wider than it is high: a longer frame shows more of the
  // wall beside the screen, a higher one more above and below it, and nothing in it is seen from
  // anywhere else. So its still can be laid under any of them exactly (journey.css, --picture-at).
  const upright = aspect > 1 ? 0 : phone;
  const wide = Math.max(1, aspect / 1.905);
  const blend = (a: number, b: number, c: number, e: number) => mix(mix(mix(a, b, approach), c, dive), e, inside);
  const arc = Math.sin(approach * Math.PI);

  const yaw = (blend(mix(-67.9, -16, upright), 39.96, 18.4, -3.6) - ROUND * on) * radians;
  const pitch = blend(mix(53.16, 68, upright) - arc * 9, 36.03, 43.98, 8.94) * radians;
  const roll = blend(mix(51, 15, upright) - arc * 10, -4, -3, 1) * radians;
  const a = Math.sin(yaw), b = Math.cos(yaw), c = Math.sin(pitch), e = Math.cos(pitch);
  const rx = Math.cos(roll), ry = Math.sin(roll);
  const right: Vec3 = [b * rx - a * c * ry, a * rx + b * c * ry, e * ry];
  const up: Vec3 = [-a * c * rx - b * ry, b * c * rx - a * ry, e * rx];
  const back: Vec3 = [a * e, -b * e, c];

  const lift = blend(0, 0, 0.185, 0.853);
  const lens = blend(31.6 + upright * 20, 49, 40, 48) * wide ** (approach - 1);
  const start = mix(23.95 * scale * wide, mix(6.68, 8.35, ease(0.445, 0.73, aspect)) * scale, upright);
  const corner = mix(2.56 * scale * wide, 1.1 * scale, phone);
  const field = mix(7.4 * wide, 4.76, phone);
  const clearing = mix(3.018 * wide, Math.max(1.31, aspect * 2.77), phone);
  // Through a change of scale the frame's width moves evenly in its logarithm.
  const span = Math.exp(blend(Math.log(start), Math.log(corner), Math.log(field), Math.log(clearing)) - CLOSER * on);
  const dist = (span * lens) / 36;

  const x = blend(mix(0.971, 0.868, upright) - 0.065 * arc, 0.604, 0.69, 0.787);
  const y = blend(mix(0.655 + 0.065 * arc, 0.824, upright), mix(0.461, 0.589, phone), mix(0.511, 0.586, phone), mix(0.419, 0.552, phone));
  const origin: [number, number] = [mix(x, 0.5, phone * approach), 1 - y];
  origin[0] += phone * inside * 0.231;
  const shift = (1 - upright) * (1 - approach) ** 2;
  const sx = -5.48 * scale * shift;
  const sy = 2.57 * scale * shift;
  origin[0] += sx / span;
  origin[1] += (sy / span) * aspect;

  const eye = back.map((v, i) => v * dist + right[i] * sx + up[i] * sy + (i === 2 ? lift : 0)) as Vec3;
  const focus = dist + blend(0.01, 0, -0.224, -0.006);
  return { right, up, back, eye, origin, focus, lens, approach, dive, inside, land, phone };
}

/** The same picture on a canvas that goes on past the stage, `left` px on one side and up to `w` in all (a
 *  turned phone's, under its notch): the stage's part of it is as it would be alone. */
export function beyond(t: number, w: number, h: number, { left, stage }: Beyond): Pose {
  const pose = camera(t, stage, h);
  pose.lens *= stage / w;
  pose.origin[0] = (left + pose.origin[0] * stage) / w;
  return pose;
}
export type Beyond = { left: number; stage: number };

/** How a phone frames the opening: the layout's height (the canvas goes on below it, under the
 *  browser's own bars), where the icon stands in the first picture, in px from the top, and how much
 *  of the frame's width that picture takes. */
export type Framing = { height: number; mark: number; zoom: number };

/** The same camera on a phone: the same path and the same look. Only the crop round the icon is the
 *  page's, so the opening's words, its link and the player each have their room. */
export function framed(t: number, w: number, h: number, { height, mark, zoom }: Framing): Pose {
  const pose = camera(t, w, height);
  const y = mix(mix(mix(mark / height, 0.568, pose.approach), 0.568, pose.dive), 0.592, pose.inside);
  pose.lens *= mix(zoom, 1, pose.approach);
  pose.origin[1] = 1 - (y * height) / h;
  return pose;
}

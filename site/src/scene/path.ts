// The journey's moments and its easing, on their own: the page moves its words with them without
// loading the scene.

export const clamp = (x: number) => Math.max(0, Math.min(1, x));
export const mix = (x: number, y: number, k: number) => x + (y - x) * k;

/** Smoothstep between two moments of the journey: 0 before `a`, 1 after `b`. */
export function ease(a: number, b: number, t: number) {
  const u = clamp((t - a) / (b - a));
  return u * u * (3 - 2 * u);
}

/** Where the journey rests: the opening, the tray, above the icon, inside it, the landing. */
export const stops = [0, 0.312, 0.61, 0.855, 1] as const;

/** The nine levels' shape at rest, when no song moves them. */
export const heights = [0.24, 0.39, 0.26, 0.68, 0.94, 0.52, 0.78, 0.41, 0.27];

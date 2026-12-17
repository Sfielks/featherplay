// What the relay accepts: its limits, room codes, names and the fields of a message. The
// Worker's entry module may export only its handler and the Durable Object class.

export const PROTOCOL = 1;
/** People in a room at most. */
export const MAX_MEMBERS = 10;
/** The largest message taken, and the largest `state` (it carries the host's Up next). */
export const MAX_MESSAGE = 1024;
export const MAX_STATE = 2048;
/** Songs of the host's Up next a state carries at most. */
export const UP_NEXT = 5;
/** How long a room waits for its host to come back before it ends. */
export const HOST_GRACE_MS = 120_000;
/** How long an empty room lasts, for someone reconnecting. */
export const EMPTY_GRACE_MS = 120_000;
/** A room whose host sent nothing for this long ends. */
export const IDLE_MS = 3 * 3600_000;
/** Messages per socket and per room each second; past them they're dropped. */
export const WINDOW_MS = 1000;
export const PER_SOCKET = 4;
export const PER_ROOM = 20;
/** Windows overrun before a socket is closed. */
export const STRIKES = 5;
/** A display name's length at most, in characters. */
export const NAME_MAX = 24;
/** How long an address that tried too many wrong codes is turned away. */
export const BLOCK_S = 600;

/** No I, L or O, no 0 or 1: they read as one another. */
export const LETTERS = "ABCDEFGHJKMNPQRSTUVWXYZ";
export const DIGITS = "23456789";

export function newCode(): string {
  const pick = (set: string) => {
    // Rejection sampling: no letter comes up more often than another.
    const limit = 256 - (256 % set.length);
    for (;;) {
      const [b] = crypto.getRandomValues(new Uint8Array(1));
      if (b < limit) return set[b % set.length];
    }
  };
  let code = "";
  for (let i = 0; i < 4; i++) code += pick(LETTERS);
  code += "-";
  for (let i = 0; i < 4; i++) code += pick(DIGITS);
  return code;
}

/** `ABCD-2345` from what the path holds (any case, with or without the dash), or null. */
export function normalizeCode(raw: string): string | null {
  const s = raw.toUpperCase().replace(/-/g, "");
  const re = new RegExp(`^[${LETTERS}]{4}[${DIGITS}]{4}$`);
  return re.test(s) ? `${s.slice(0, 4)}-${s.slice(4)}` : null;
}

/**
 * A display name as typed: control, format (bidi overrides, zero-width), private-use and
 * unassigned characters dropped, spaces folded, trimmed, `NAME_MAX` characters at most.
 * The same rule as `clean_name` in the app.
 */
export function cleanName(raw: string | null): string {
  const s = (raw ?? "")
    .replace(/\p{C}/gu, "")
    .replace(/\s+/gu, " ")
    .trim();
  return [...s].slice(0, NAME_MAX).join("").trim();
}

/** A YouTube video id: exactly 11 of `A-Z a-z 0-9 _ -`. */
export function isVideoId(v: unknown): v is string {
  return typeof v === "string" && /^[A-Za-z0-9_-]{11}$/.test(v);
}

export function count(v: unknown): number | null {
  return typeof v === "number" && Number.isFinite(v) && v >= 0 ? Math.floor(v) : null;
}

/** A position in the song: 0 up to its length (when known); null if it isn't a number. */
export function clampPosition(v: unknown, length?: number | null): number | null {
  if (typeof v !== "number" || !Number.isFinite(v)) return null;
  const p = Math.max(0, Math.floor(v));
  return typeof length === "number" ? Math.min(p, length) : p;
}

export function str(v: unknown, max: number): string | null {
  return typeof v === "string" ? [...v.replace(/\p{C}/gu, "")].slice(0, max).join("") : null;
}

/** A track as the protocol has it, or null; long text cut, unknown fields dropped. */
export function track(v: unknown, covers: boolean): Record<string, unknown> | null {
  if (typeof v !== "object" || v === null) return null;
  const t = v as Record<string, unknown>;
  const title = str(t.title, 200);
  if (!isVideoId(t.id) || title === null) return null;
  const artists = Array.isArray(t.artists)
    ? t.artists
        .map((a) => str(a, 100))
        .filter((a) => a !== null)
        .slice(0, 4)
    : [];
  const out: Record<string, unknown> = { id: t.id, title, artists };
  const album = str(t.album, 200);
  if (album !== null) out.album = album;
  const duration = count(t.duration_ms);
  if (duration !== null && duration <= 24 * 3600_000) out.duration_ms = duration;
  // Covers come from YouTube's image hosts only, as https links.
  const thumbnail = covers ? str(t.thumbnail, 400) : null;
  if (thumbnail && /^https:\/\/[a-z0-9.-]*(ytimg\.com|googleusercontent\.com)\//.test(thumbnail)) {
    out.thumbnail = thumbnail;
  }
  return out;
}

/** The host's state as the protocol has it, or null. */
export function playState(msg: Record<string, unknown>): Record<string, unknown> | null {
  const t = msg.track === null || msg.track === undefined ? null : track(msg.track, true);
  if (msg.track && !t) return null;
  const upNext = Array.isArray(msg.up_next)
    ? msg.up_next
        .slice(0, UP_NEXT)
        .map((u) => track(u, false))
        .filter((u) => u !== null)
    : [];
  return {
    track: t,
    position_ms: clampPosition(msg.position_ms, t?.duration_ms as number | undefined) ?? 0,
    playing: msg.playing === true,
    up_next: upNext,
  };
}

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
/** How long a guest whose connection dropped gets back into a locked room. */
export const GUEST_GRACE_MS = 120_000;
/** A room whose host sent nothing for this long ends. */
export const IDLE_MS = 3 * 3600_000;
/** Messages per socket and per room each second; past them they're dropped. The room's
 *  limit holds the guests together; the host is held only by its own. */
export const WINDOW_MS = 1000;
export const PER_SOCKET = 4;
export const PER_ROOM = 20;
/** Windows a socket overran itself before it's closed, counted within `STRIKE_SPAN_MS` of
 *  the first. */
export const STRIKES = 5;
export const STRIKE_SPAN_MS = 60_000;
/** Messages in one window past which a socket is closed at once: each still wakes the room
 *  and counts toward the day's requests, so a flood mustn't last its `STRIKES` windows. */
export const FLOOD = 4 * PER_SOCKET;
/** A song's length at most, and so a position's when the song's length isn't known. */
export const MAX_LENGTH_MS = 24 * 3600_000;
/** A display name's length at most, in characters. */
export const NAME_MAX = 24;
/** How long an address that tried too many wrong codes is turned away. */
export const BLOCK_S = 600;
/** How often the salt of address hashes changes (at 00:00 UTC). */
export const DAY_MS = 24 * 3600_000;
/** Removed members' tokens a room keeps at most. */
export const MAX_REMOVED = 50;
/** Tokens of dropped guests a room keeps at most (the newest). Those of the guests in the
 *  room are always kept. */
export const MAX_TOKENS = 50;

/** No I, L or O, no 0 or 1: they read as one another. */
export const LETTERS = "ABCDEFGHJKMNPQRSTUVWXYZ";
export const DIGITS = "23456789";

const CODE_RE = new RegExp(`^[${LETTERS}]{4}[${DIGITS}]{4}$`);

export function newCode(): string {
  // Draw a batch once so one CSPRNG call almost always fills all 8 characters.
  const buf = new Uint8Array(16);
  let at = buf.length;
  const nextByte = () => {
    if (at >= buf.length) {
      crypto.getRandomValues(buf);
      at = 0;
    }
    return buf[at++];
  };
  const pick = (set: string) => {
    // Rejection sampling: no letter comes up more often than another.
    const limit = 256 - (256 % set.length);
    for (;;) {
      const b = nextByte();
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
  return CODE_RE.test(s) ? `${s.slice(0, 4)}-${s.slice(4)}` : null;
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
  if (s.length <= NAME_MAX) return s;
  return [...s].slice(0, NAME_MAX).join("").trim();
}

/** Letters that look like a Latin one or a digit's, in lower case, as the one they look like:
 *  the common ones of Cyrillic and Greek, and Latin's own. */
const LOOK_ALIKES = new Map(
  [
    ["a", "\u0430\u03B1\u0251"],
    ["b", "\u0432\u03B2"],
    ["c", "\u0441\u03F2"],
    ["d", "\u0501"],
    ["e", "\u0435\u03B5"],
    ["g", "\u0261"],
    ["h", "\u043D\u04BB\u03B7"],
    ["i", "l1|\u0131\u0456\u04CF\u03B9"],
    ["j", "\u0458\u03F3"],
    ["k", "\u043A\u03BA"],
    ["m", "\u043C\u03BC"],
    ["n", "\u03BD"],
    ["o", "0\u043E\u03BF\u0585"],
    ["p", "\u0440\u03C1"],
    ["q", "\u051B"],
    ["s", "\u0455"],
    ["t", "\u0442\u03C4"],
    ["u", "\u057D"],
    ["w", "\u051D"],
    ["x", "\u0445\u03C7"],
    ["y", "\u0443\u03C5"],
    ["z", "\u03B6"],
  ].flatMap(([latin, like]) => [...like].map((c) => [c, latin] as const)),
);

/** What a name looks like, for comparing: its case, spaces, invisible characters and
 *  look-alike letters folded. Never shown. */
function looks(name: string): string {
  const plain = name
    .normalize("NFKC")
    .toLowerCase()
    .replace(/[\s\u2800\p{Default_Ignorable_Code_Point}]/gu, "");
  return [...plain].map((c) => LOOK_ALIKES.get(c) ?? c).join("");
}

/** `name`, with a number after it if one of `taken` looks the same ("Ana 2"), within
 *  `NAME_MAX`. */
export function freeName(name: string, taken: string[]): string {
  const used = new Set(taken.map(looks));
  let free = name;
  for (let n = 2; used.has(looks(free)); n++) {
    const number = ` ${n}`;
    free = [...name].slice(0, NAME_MAX - number.length).join("").trim() + number;
  }
  return free;
}

/** A YouTube video id: exactly 11 of `A-Z a-z 0-9 _ -`. */
export function isVideoId(v: unknown): v is string {
  return typeof v === "string" && /^[A-Za-z0-9_-]{11}$/.test(v);
}

/** A token as the relay makes them (host and member tokens): 32 hex digits. */
export function isToken(v: unknown): v is string {
  return typeof v === "string" && /^[0-9a-f]{32}$/.test(v);
}

export function count(v: unknown): number | null {
  return typeof v === "number" && Number.isFinite(v) && v >= 0 ? Math.floor(v) : null;
}

/** A position in the song: 0 up to its length (`MAX_LENGTH_MS` when it isn't known); null if
 *  it isn't a number. */
export function clampPosition(v: unknown, length?: number | null): number | null {
  if (typeof v !== "number" || !Number.isFinite(v)) return null;
  const p = Math.max(0, Math.floor(v));
  return Math.min(p, typeof length === "number" ? length : MAX_LENGTH_MS);
}

/** A cover from YouTube's image hosts or their subdomains, as an https link. */
export function isCover(url: string): boolean {
  return url.length <= 400 && /^[\x21-\x7e]+$/.test(url) &&
    /^https:\/\/([a-z0-9-]+\.)*(ytimg\.com|googleusercontent\.com)\/./.test(url);
}

/**
 * What the per-address limits and the removed list count as one address: an IPv4 address,
 * or an IPv6 address's /64 (one line or household gets a whole /64, so a single address of
 * it is free to change).
 */
export function addressKey(ip: string): string {
  if (!ip.includes(":")) return ip;
  const [head, tail = ""] = ip.toLowerCase().split("::");
  const h = head ? head.split(":") : [];
  const t = tail ? tail.split(":") : [];
  // An IPv4 address written as IPv6 (::ffff:192.0.2.1) is that IPv4 address.
  const last = (t.length ? t : h).at(-1) ?? "";
  if (last.includes(".")) return last;
  const zeros = ip.includes("::") ? Array(Math.max(0, 8 - h.length - t.length)).fill("0") : [];
  const groups = [...h, ...zeros, ...t];
  return `${groups.slice(0, 4).map((g) => (parseInt(g, 16) || 0).toString(16)).join(":")}::/64`;
}

export function str(v: unknown, max: number): string | null {
  if (typeof v !== "string") return null;
  const s = v.replace(/\p{C}/gu, "");
  return s.length <= max ? s : [...s].slice(0, max).join("");
}

/** A track as the protocol has it, or null; long text cut, unknown fields dropped. */
export function track(v: unknown): Record<string, unknown> | null {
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
  if (duration !== null && duration <= MAX_LENGTH_MS) out.duration_ms = duration;
  // Covers come from YouTube's image hosts only, as https links.
  if (typeof t.thumbnail === "string" && isCover(t.thumbnail)) {
    out.thumbnail = t.thumbnail;
  }
  return out;
}

/** When the host was last known to be active: when it sent its state, or while that state
 *  plays a song of known length, when the song ends (1x, as the app plays). A host plays a
 *  long mix or sleep video without sending anything until the song changes, so a room isn't
 *  idle while its song still plays. */
export function activeAt(state: Record<string, unknown> | null, stateAt: number): number {
  if (!state || state.playing !== true) return stateAt;
  const track = state.track as Record<string, unknown> | null;
  const duration = track?.duration_ms;
  const position = state.position_ms;
  if (typeof duration !== "number" || typeof position !== "number") return stateAt;
  return stateAt + Math.max(0, duration - position);
}

/** The host's state as the protocol has it, or null. */
export function playState(msg: Record<string, unknown>): Record<string, unknown> | null {
  const t = msg.track === null || msg.track === undefined ? null : track(msg.track);
  if (msg.track && !t) return null;
  const upNext = Array.isArray(msg.up_next)
    ? msg.up_next
        .slice(0, UP_NEXT)
        .map(track)
        .filter((u) => u !== null)
    : [];
  return {
    track: t,
    position_ms: clampPosition(msg.position_ms, t?.duration_ms as number | undefined) ?? 0,
    playing: msg.playing === true,
    up_next: upNext,
  };
}

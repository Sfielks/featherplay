// Listen together's room codes and join links, as the app reads them
// (crates/integrations/src/together.rs `RoomCode::parse`): keep the two in step.

/** Where a join link points: this site's join page, then the code. */
export const JOIN_PATH = "/join/";
/** The letters a room code uses: no I, L or O, which read as 1 and 0. */
export const CODE_LETTERS = "ABCDEFGHJKMNPQRSTUVWXYZ";
/** The digits a room code uses: no 0 or 1, which read as O and I. */
export const CODE_DIGITS = "23456789";

/**
 * A code as typed or pasted, `ABCD-2345`: any case, with or without its dash or spaces, or a
 * join link (anything up to `/join/`, then the code, a trailing slash, query or fragment
 * after it). Null when it isn't four of `CODE_LETTERS` then four of `CODE_DIGITS`.
 */
export function parseRoomCode(input: string): string | null {
  let s = input.trim();
  const at = s.indexOf(JOIN_PATH);
  if (at >= 0) s = s.slice(at + JOIN_PATH.length).split(/[/?#]/)[0];
  const chars = [...s].filter((c) => !/[- \u2010-\u2015]/.test(c)).map((c) => (/^[a-z]$/.test(c) ? c.toUpperCase() : c));
  if (chars.length !== 8) return null;
  for (const [i, c] of chars.entries()) {
    if (!(i < 4 ? CODE_LETTERS : CODE_DIGITS).includes(c)) return null;
  }
  return `${chars.slice(0, 4).join("")}-${chars.slice(4).join("")}`;
}

/** The code in a page address's fragment (`#ABCD-2345`, percent-encoded or not); null when
 *  there's none or its encoding is broken. */
export function hashRoomCode(hash: string): string | null {
  let s = hash.replace(/^#/, "");
  try {
    s = decodeURIComponent(s);
  } catch {
    return null;
  }
  return parseRoomCode(s);
}

/** The link that opens featherplay at the room, where featherplay registered it. */
export const appLink = (code: string) => `featherplay://join/${code}`;

// The built set's songs as the specs look them up (tsconfig.json's @song-set names the set):
// the song every player starts on, lines of its lyrics to aim at, and the song's colours in the
// forms the page computes them. Nothing here names a song: any set's data will do.
import { readdirSync, readFileSync } from "node:fs";
import { demoStart, songs, type LyricLine, type Song } from "../src/data/songs";
import { currentLineIndex } from "../src/demo/player";

/** Text as a literal piece of a RegExp. */
export const esc = (t: string) => t.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** The song every player starts on. */
export const opening = songs.find((s) => s.id === demoStart.songId)!;

/** A line as the page reads it: its words, then its romanization if it has one. */
export const lineText = (l: LyricLine) => (l.ro ? `${l.line} ${l.ro}` : l.line);

/** A line's button by its accessible name: its words, with or without the romanization after. */
export const lineName = (l: LyricLine) => new RegExp(`^${esc(l.line)}( |$)`);

/** The line being sung where every player starts (none if the start is before the first). */
export const startLine: LyricLine | undefined = opening.lyrics[currentLineIndex(opening, demoStart.positionMs)];

/**
 * A line to seek to in a song: not the one sung at the start, and with words no other line of
 * the song has (so a lookup by its words finds it alone); the first such line after the start
 * that still has one after it, so it's in view where the lines follow the song (a whole song's
 * later lines sit below the view until scrolled to). Also that next line, which a playing song
 * may have moved on to.
 */
export function aimLine(song: Song = opening) {
  const at = song === opening ? currentLineIndex(song, demoStart.positionMs) : -1;
  const own = (i: number) => song.lyrics.filter((l) => l.line === song.lyrics[i].line).length === 1;
  for (let i = at + 1; i < song.lyrics.length - 1; i++) {
    if (own(i)) return { line: song.lyrics[i], next: song.lyrics[i + 1] };
  }
  throw new Error(`no line of ${song.id} to aim at`);
}

/**
 * A line a few after the one sung at the start, words repeated or not (a chorus): find it by its
 * time (`data-at`), which no other line has. Near enough to be in view where the lines follow the
 * song. Also the line after it, which a playing song may have moved on to.
 */
export function nearLine(song: Song = opening, ahead = 2) {
  const at = song === opening ? currentLineIndex(song, demoStart.positionMs) : -1;
  const i = Math.min(at + ahead, song.lyrics.length - 2);
  return { line: song.lyrics[i], next: song.lyrics[i + 1] };
}

const channels = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));

/** A #rrggbb colour as a computed style gives it: rgb(r, g, b). */
export const rgb = (hex: string) => `rgb(${channels(hex).join(", ")})`;

/** A #rrggbb colour as a computed style gives one mixed in sRGB: color(srgb r g b). */
export const srgb = (hex: string) => `color(srgb ${channels(hex).map((c) => Number((c / 255).toPrecision(6))).join(" ")})`;

/** WCAG relative luminance of a #rrggbb colour. */
export const luminance = (hex: string) => {
  const [r, g, b] = channels(hex).map((c) => {
    const s = c / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};

/** One of a song's Now playing colours (`--fd-top`, `--fl-top`, ...), from its set's fields.css
 *  (scripts/fields.mjs writes it; song ids are unique across sets). */
export function field(id: string, prop: string): string {
  const sets = new URL("../src/sets/", import.meta.url);
  for (const set of readdirSync(sets)) {
    const css = readFileSync(new URL(`${set}/fields.css`, sets), "utf8");
    const rule = new RegExp(`\\[data-song="${esc(id)}"\\]\\s*\\{([^}]*)\\}`).exec(css);
    const value = rule && new RegExp(`${esc(prop)}:\\s*(#[0-9a-f]{6})`, "i").exec(rule[1]);
    if (value) return value[1];
  }
  throw new Error(`no ${prop} for ${id} in any set's fields.css`);
}

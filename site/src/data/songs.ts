// The demo's songs, from the song set the site is built with (src/data/song-set.ts picks it;
// the sets are under src/sets/, each with its covers' colours and every text naming its songs).
// Every player, the credit line, the pieces, the lyric card, the page glow and the desk start
// from `songs[0]`. Each song has a cover of its own.
import { set } from "@song-set/songs";
import type { Song } from "./song-types";

export type { LyricLine, Rich, Song, SongSet } from "./song-types";
export { set };

export const songs: Song[] = set.songs;

/** The set has sound: songs the demo plays whole, once the visitor presses play. A silent set
 *  shows no Sound switch and keeps the first screen's button to "Try the player". */
export const hasSound = songs.some((s) => !!s.clip);

/** Where every player on the page starts: paused in the first song, on the lyrics. */
export const demoStart = { songId: songs[0].id, positionMs: set.startMs };

/** The line wherever the songs show: whose they are. */
export const ownership = "Songs and covers belong to their owners; featherplay isn’t connected with them.";

export const songById = (id: string) => songs.find((s) => s.id === id) ?? null;

/** Each cover once, by the first song with it: where covers stand side by side (the first
 *  screen's shelf, Make it yours' covers) no cover shows twice. (Each song has its own cover,
 *  so this is every song; kept for a set where songs would share one.) */
export const releases = songs.filter((s, i) => songs.findIndex((o) => o.cover === s.cover) === i);

/**
 * The songs in an order where no two neighbours share a cover (for rows of cards), as near the
 * given order as that allows: each place takes the first song left whose cover differs from
 * the one before and still leaves the rest a way to be spaced. Where none does, the order stays.
 */
export function spaced(list: Song[]): Song[] {
  const left = [...list];
  const out: Song[] = [];
  const fits = (rest: Song[], first: string) => {
    const n = rest.length;
    return rest.every((s) => {
      const k = rest.filter((o) => o.cover === s.cover).length;
      return k <= (s.cover === first ? Math.floor(n / 2) : Math.floor((n + 1) / 2));
    });
  };
  while (left.length) {
    const prev = out.at(-1)?.cover;
    const i = left.findIndex((s, j) => s.cover !== prev && fits(left.filter((_, k) => k !== j), s.cover));
    out.push(...left.splice(i < 0 ? 0 : i, 1));
  }
  return out;
}

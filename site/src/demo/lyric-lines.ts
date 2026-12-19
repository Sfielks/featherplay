// A song's synced lines as buttons in a list, and which of them is sung now: one module for
// the replica's lyrics (and its side panel) and the lyric card. Each line
// is a button that seeks to it (its time in data-at); its state is "past", "current" or "next".

import type { Song } from "../data/songs";

export type LineOptions = {
  /** The button's class (the replica's and the showcase's "line", the card's "lc-line"). */
  className: string;
  /** Marks a line after a long gap as a new verse (the showcase's spacing). */
  verses?: boolean;
};

/** A long gap before a line: a new verse. */
const VERSE_GAP_MS = 5200;

/** The song's lines as list items, each holding its button, all "next" to start with. */
export function lineItems(song: Song, { className, verses = false }: LineOptions): HTMLLIElement[] {
  return song.lyrics.map((l, i) => {
    const li = document.createElement("li");
    if (verses && i > 0 && l.atMs - song.lyrics[i - 1].atMs > VERSE_GAP_MS) li.className = "verse";
    const b = document.createElement("button");
    b.type = "button";
    b.className = className;
    b.dataset.at = String(l.atMs);
    b.dataset.state = "next";
    b.dataset.d = "0";
    const jp = document.createElement("span");
    jp.className = "jp";
    jp.lang = song.lyricsLang;
    jp.textContent = l.line;
    b.append(jp);
    if (l.ro) {
      const ro = document.createElement("span");
      ro.className = "ro";
      ro.textContent = l.ro;
      b.append(" ", ro);
    }
    li.append(b);
    return li;
  });
}

/** How far line `i` is from the one sung (`index`), for the lyrics' depth blur: 0 to 3, three
 *  and more alike, 0 for every line before the first is sung (lyrics.slint `distance`). */
export const lineDistance = (i: number, index: number): number => (index < 0 ? 0 : Math.min(3, Math.abs(i - index)));

/** Marks line `index` the current one in `list` (its buttons of `selector`), the ones before
 *  it past, the rest next, each with its distance from it (data-d); the current one is
 *  aria-current. -1: none sung yet. */
export function markLines(list: ParentNode, selector: string, index: number): void {
  list.querySelectorAll<HTMLElement>(selector).forEach((b, i) => {
    const state = i < index ? "past" : i === index ? "current" : "next";
    const distance = String(lineDistance(i, index));
    if (b.dataset.state !== state) b.dataset.state = state;
    if (b.dataset.d !== distance) b.dataset.d = distance;
    if (i === index) b.setAttribute("aria-current", "true");
    else b.removeAttribute("aria-current");
  });
}

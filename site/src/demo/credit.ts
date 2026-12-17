// Keeps every `[data-credit]` on the page (src/components/PlayerCredit.astro) on the song
// the demo has loaded: its title, artist, its own parts (src/data/song-types.ts `credit`) and
// its place on the credits page.

import type { Rich, Song } from "../data/songs";
import type { Player } from "./player";

/** A part of the credit, then its separator, as PlayerCredit.astro writes them (each node
 *  marked `data-credit-part`, so the next song's replace them). */
function part(run: Rich): Element[] {
  const el = (tag: string, text = "", cls = "") => {
    const e = document.createElement(tag);
    e.textContent = text;
    if (cls) e.className = cls;
    return e;
  };
  const words = el("span");
  for (const p of run) {
    if (typeof p === "string") words.append(p);
    else {
      const e = el(p.href ? "a" : p.work ? "i" : "span", p.text);
      if (e instanceof HTMLAnchorElement) e.href = p.href!;
      words.append(e);
    }
  }
  // A word joiner: no line starts with the separator.
  words.append("\u2060");
  const dot = el("span", "·", "dot");
  dot.setAttribute("aria-hidden", "true");
  const nodes = [words, dot, el("span", ", ", "visually-hidden"), el("wbr")];
  for (const n of nodes) n.setAttribute("data-credit-part", "");
  return nodes;
}
const parts = (song: Song) => song.credit.flatMap(part);

export function bindCredits(player: Player): void {
  const credits = [...document.querySelectorAll<HTMLElement>("[data-credit]")];
  if (!credits.length) return;
  let shown: string | null = null;
  player.subscribe((s) => {
    const song = s.song;
    if (!song || song.id === shown) return;
    shown = song.id;
    for (const el of credits) {
      // A credit kept by its own section (the lyrics showcase names the song it shows).
      if (el.hasAttribute("data-credit-own")) continue;
      const title = el.querySelector("[data-credit-title]");
      const artist = el.querySelector("[data-credit-artist]");
      const all = el.querySelector<HTMLAnchorElement>("[data-credit-all]");
      if (all) all.href = `/credits#${song.id}`;
      if (title) title.textContent = `“${song.title}”`;
      if (artist) artist.textContent = song.artist;
      for (const old of el.querySelectorAll("[data-credit-part]")) old.remove();
      all?.before(...parts(song));
    }
  });
}

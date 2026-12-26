// What only a desktop's page does (761 px wide and up): the scroll story, the shelf's sleeves, the
// window moved by hand, the song keys, the first screen's notes and the shapes' switch. Loaded by
// home.ts there, and nowhere else: a phone's page has phone.ts instead. Once here it stays; each part
// is quiet while the page is narrow.
import type { Player } from "../demo/player";
import { whenWindow } from "../demo/window";
import { bindDrag } from "../demo/window-drag";
import { startFirstNotes } from "./first-notes";
import { bindKeys } from "./keys";
import { startShapes } from "./shapes";
import { bindShelf } from "./shelf";
import { startStory } from "./story";
import { bindWindowFade } from "./window-fade";

export function startDesk(player: Player): void {
  whenWindow.then(bindDrag);
  bindWindowFade();
  bindKeys(player);
  startFirstNotes();
  const shelf = document.querySelector<HTMLElement>("[data-shelf]");
  if (shelf) bindShelf(shelf, player);
  startStory(player);
  startShapes(player);
  // A tablet's link for the computer (boot.js: data-handheld, data-share). A phone turned on its side has its own.
  const send = document.querySelector<HTMLElement>("#download [data-send]");
  if (send && !send.onclick)
    send.onclick = () => navigator.share({ title: "featherplay", url: `${document.querySelector<HTMLLinkElement>('link[rel="canonical"]')!.href}#download` }).catch(() => {});
}

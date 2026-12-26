import type { Song } from "../data/songs";

export function readSongs(): Song[] {
  const data = document.querySelector<HTMLTemplateElement>("template[data-songs]")!;
  return JSON.parse(data.content.textContent!);
}

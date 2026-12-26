// The site's songs as the scene takes them: the cover, the set's lights for it, and its ground
// as Now playing paints it. The page needs src/sets/free/fields.css loaded, which holds those.
import { parse } from "../data/colour";
import { songs } from "../scripts/page-songs";
import { lights } from "../sets/free/scene";
import type { Vec3 } from "./camera";
import type { SceneSong } from "./scene";

const rgb = (hex: string): Vec3 => parse(hex).map((v) => v / 255) as Vec3;

export function sceneSongs(): SceneSong[] {
  const probe = document.body.appendChild(document.createElement("i"));
  const made = songs.map(({ id, cover }) => {
    probe.dataset.song = id;
    const css = getComputedStyle(probe);
    const ground = (name: string) => rgb(css.getPropertyValue(name).trim());
    return { cover, dye: rgb(lights[id].dye), glaze: rgb(lights[id].glaze), ground: { dark: ground("--fd-ground"), light: ground("--fl-ground") } };
  });
  probe.remove();
  return made;
}

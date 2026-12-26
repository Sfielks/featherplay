// What the scene downloads: the plates and the cells named in manifest.json (written by
// scripts/scene-assets.mjs) and the songs' covers. Nothing here runs until the page asks for
// the scene.
import { readCells } from "./field";
import { cells as packed, project as screen, tray as close } from "./manifest.json";
import { COVER, type Assets } from "./renderer";

const folder = "/scene/";

async function get(url: string) {
  const answer = await fetch(url);
  if (!answer.ok) throw new Error(`${url}: ${answer.status}`);
  return answer;
}

/** Decoded off the main thread. */
const picture = async (url: string, options?: ImageBitmapOptions) => createImageBitmap(await (await get(url)).blob(), options);

/** The widest plate, which the GPU's largest texture has to hold. */
export const widest = Math.max(screen.width, close.width);

export async function loadAssets(covers: string[]): Promise<Assets> {
  const [project, tray, cells, ...rest] = await Promise.all([
    picture(folder + screen.file),
    picture(folder + close.file),
    get(folder + packed.file).then((answer) => answer.arrayBuffer()),
    ...covers.map((url) => picture(url, { resizeWidth: COVER, resizeHeight: COVER })),
  ]);
  return { project, tray, covers: rest, cells: readCells(cells) };
}

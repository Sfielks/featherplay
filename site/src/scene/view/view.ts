// Drives the scene from the dev view's controls, the way a page would.
import "../../sets/free/fields.css";
import type { Scene } from "../scene";
import { sceneSongs } from "../songs";
import { stills } from "../stills";

declare global {
  interface Window {
    /** The open scene, for the console and the tests. */
    scene?: Scene;
  }
}

const canvas = document.querySelector("canvas")!;
const still = document.querySelector("img")!;
const form = document.querySelector("form")!;
const field = (name: string) => form.elements.namedItem(name) as HTMLInputElement;
const state = form.elements.namedItem("state") as HTMLOutputElement;

const asked = new URLSearchParams(location.search);
for (const name of ["t", "song", "theme"]) if (asked.has(name)) field(name).value = asked.get(name)!;
document.body.classList.toggle("bare", asked.has("bare"));
if (asked.get("webgl") === "off") canvas.getContext = () => null;

const theme = () => field("theme").value as keyof typeof stills;
const values = () => ({ progress: Number(field("t").value), song: Number(field("song").value), light: Number(theme() === "light") });

/** The still for the nearest of the first three stops. */
function showStill() {
  const { progress } = values();
  const stop = progress < 0.156 ? "work" : progress < 0.461 ? "tray" : "icon";
  still.src = stills[theme()][stop].src;
  still.classList.toggle("opening", stop === "work");
}
showStill();

const { openScene } = await import("../scene");
const opened = await openScene(canvas, {
  songs: sceneSongs(),
  ...values(),
  onFrame(now) {
    if (!field("moving").checked) return false;
    opened.ok && opened.scene.setLevels(Array.from({ length: 9 }, (_, i) => 0.5 + 0.4 * Math.sin(now / 160 + i * 1.9)));
    return true;
  },
  onLost: () => show("lost"),
  onRestored: () => show("drawn"),
});

function show(name: string) {
  state.value = name;
  canvas.classList.toggle("drawn", name === "drawn");
}

if (opened.ok) {
  const { scene } = opened;
  window.scene = scene;
  scene.start();
  addEventListener("resize", () => scene.resize());
  form.addEventListener("input", () => {
    const { progress, song, light } = values();
    scene.setProgress(progress);
    scene.setSong(song);
    scene.setLight(light);
    scene.wake();
  });
  show("drawn");
} else {
  if (opened.error) console.error(opened.error);
  show(opened.reason);
}
form.addEventListener("input", showStill);
form.addEventListener("click", (event) => {
  const stop = (event.target as HTMLElement).dataset.stop;
  if (stop === undefined) return;
  field("t").value = stop;
  form.dispatchEvent(new Event("input"));
});

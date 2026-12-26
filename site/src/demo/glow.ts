// The playing song's colour on the page (--song). It is set on a few colour roots (each
// section, the bar, the footer, the selection's layers), never on the root: a change there
// would restyle every element of the page once, a frame of 80 ms at 4x CPU in every song change.
// A root in or near view (a screen ahead) takes the new colour at once, and what paints it in
// there fades to it (system.css --paint); one further away takes it as it comes within a
// screen, while it is still marked out of view, so with no fade. The replicas set their own.

const SECTIONS = "main > section, body > footer";
const ALWAYS = "[data-site-bar], .sel-layer";

let current = "";
let io: IntersectionObserver | null = null;
const near = new WeakSet<Element>();
const watched = new WeakSet<Element>();

function apply(el: HTMLElement) {
  if (current && el.style.getPropertyValue("--song") !== current) el.style.setProperty("--song", current);
}

function watch() {
  io ??= new IntersectionObserver(
    (es) => {
      for (const e of es) {
        if (e.isIntersecting) {
          near.add(e.target);
          apply(e.target as HTMLElement);
        } else near.delete(e.target);
      }
    },
    { rootMargin: "100% 0px" },
  );
  for (const r of document.querySelectorAll<HTMLElement>(SECTIONS)) {
    if (watched.has(r)) continue;
    watched.add(r);
    io.observe(r);
  }
}

export function setGlow(colour: string): void {
  if (colour === current) return;
  current = colour;
  watch();
  for (const r of document.querySelectorAll<HTMLElement>(SECTIONS)) {
    if (near.has(r)) apply(r);
  }
  // Always on screen. Selection layers may be replaced when a preference changes.
  for (const r of document.querySelectorAll<HTMLElement>(ALWAYS)) apply(r);
}

/** The colour now (the selection's layers take it when they are made). */
export const songColour = () => current;

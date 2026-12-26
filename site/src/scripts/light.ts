// The desk (Desk.astro) lit or calm by the section in view.
import { visitorMoved } from "./settled";

export function lightDesk(desk: HTMLElement | null): void {
  // Light the opening, demo and colour picker. Keep the download section
  // calm, and the footer under it, which lies on the same ground.
  const opening = document.querySelector("[data-opening]");
  const stage = document.querySelector("[data-stage]");
  const yours = document.querySelector("#yours");
  if (desk && stage) {
    const lit = new Set<Element>();
    let atYours = false;
    // Before the visitor has moved the page (a load or a reload partway down, settled.ts) the
    // calm is there at once: the lit corner doesn't flare and fade where the page landed.
    const set = () => {
      const low = !lit.size && !atYours;
      if (low === desk.hasAttribute("data-low") && desk.hasAttribute("data-ready")) return;
      const instant = !visitorMoved();
      desk.toggleAttribute("data-ready", true);
      if (instant) desk.toggleAttribute("data-instant", true);
      desk.toggleAttribute("data-low", low);
      if (instant) requestAnimationFrame(() => requestAnimationFrame(() => desk.removeAttribute("data-instant")));
    };
    // The opening and the demo share one field of light, even when the demo
    // starts below the viewport. Apply a batch of crossings together.
    const top = new IntersectionObserver((entries) => {
      for (const e of entries) {
        if (e.isIntersecting) lit.add(e.target);
        else lit.delete(e.target);
      }
      set();
    }, { rootMargin: "-50% 0px 0px 0px" });
    if (opening) top.observe(opening);
    top.observe(stage);
    if (yours) new IntersectionObserver(([e]) => ((atYours = e.isIntersecting), set()), { rootMargin: "-45% 0px -45% 0px" }).observe(yours);
  }
}

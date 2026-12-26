// A link to a place on this page (the bar's sections, Back to top, the first screen's
// Download) glides there: the root scrolls smoothly for that one jump. The page doesn't set
// scroll-behavior: smooth for good (base.css), so the browser's own jumps as a page loads (to
// a #section, or back to where a reload left it) are instant. Reduced motion: every jump is
// instant.
//
// A glide's end is fixed as it starts, so any section still waiting to be laid out just after
// load (src/scripts/release.ts) is laid out first: the target is where the link says, and
// nothing moves under the glide. The browser's scroll anchoring is off while it runs: a change
// of layout on the way must not shift the glide's end, or stop it (Firefox).

import { releaseAll } from "./release";

let started = false;

/** Only react to a link that navigates this tab within the current page. */
export function pageHash(e: MouseEvent): string {
  if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return "";
  const link = (e.target as Element | null)?.closest?.("a[href*='#']");
  if (!(link instanceof HTMLAnchorElement) || (link.target && link.target !== "_self") || link.hasAttribute("download")) return "";
  return link.origin === location.origin && link.pathname === location.pathname && link.search === location.search ? link.hash : "";
}

export function bindAnchors(): void {
  if (started) return;
  started = true;
  const root = document.documentElement;
  let clear = 0;
  const done = () => {
    clearTimeout(clear);
    root.style.scrollBehavior = "";
    root.style.overflowAnchor = "";
  };
  // Bubbling to the document: anything that handles the click itself has had its turn.
  document.addEventListener("click", (e) => {
    if (!pageHash(e)) return;
    // Let the opening yield before the browser starts to scroll, even for a keyboard shortcut.
    dispatchEvent(new Event("anchorjump"));
    releaseAll();
    if (!matchMedia("(prefers-reduced-motion: reduce)").matches) {
      root.style.scrollBehavior = "smooth";
      root.style.overflowAnchor = "none";
    }
    removeEventListener("scrollend", done);
    addEventListener("scrollend", done, { once: true });
    clearTimeout(clear);
    clear = window.setTimeout(done, 2500);
  });
}

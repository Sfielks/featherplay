// Questions (Questions.astro): native <details>, each on its own, so the keyboard and find-in-page
// work, and without script they simply open. Several can be open together: closing one because
// another opened moved the question just clicked by the height of the answer above it. So a
// question stays exactly where it was pressed, and only what is below it slides, eased by fold.ts.
// (The list opts out of the browser's scroll anchoring, which would
// scroll the page to keep some line below still.) Near the end of the page, where a closing answer
// would pull the page up, the list keeps just the height that takes, and gives it back as the reader
// scrolls up. Reduced motion: at once.
// A link to a question (#official, #connects, #uninstall) opens its answer, at the click.
//
// On a phone one group shows at a time, its name picked in the row above it, and an answer opens in
// the page's sheet (src/scripts/below/sheet.ts): over whatever is being read when a link asks for it.

import { pageHash } from "./anchors";
import { foldDetails, settle } from "./fold";

/** An incoming fragment need not be valid percent-encoded text. */
export function faqTarget(root: HTMLElement, hash: string) {
  let id: string;
  try {
    id = decodeURIComponent(hash.slice(1));
  } catch {
    return null;
  }
  const target = id ? document.getElementById(id) : null;
  return target && root.contains(target) ? target : null;
}

export function bindFaq(root: HTMLElement): void {
  const all = [...root.querySelectorAll<HTMLDetailsElement>("details")];

  const phone = matchMedia("(width < 761px)");
  const page = document.documentElement;
  let held = false;
  /** Holds the list at `height`, or at its own again. */
  function hold(height = 0) {
    held = height > 0;
    root.style.minHeight = held ? `${height}px` : "";
  }
  const giveBack = () => {
    if (!held) return;
    const spare = page.scrollHeight - scrollY - innerHeight;
    const { paddingBottom, borderBottomWidth } = getComputedStyle(root);
    const end = root.lastElementChild!.getBoundingClientRect().bottom - root.getBoundingClientRect().top + parseFloat(paddingBottom) + parseFloat(borderBottomWidth);
    if (phone.matches || root.offsetHeight - spare <= end) hold();
    else if (spare > 0) hold(root.offsetHeight - spare);
  };
  addEventListener("scroll", giveBack, { passive: true });
  addEventListener("resize", giveBack);
  const names = [...document.querySelectorAll<HTMLAnchorElement>("[data-faq-index] a")];

  const bodyOf = (d: HTMLDetailsElement) => d.querySelector<HTMLElement>("[data-answer]")!;
  const isOpen = (d: HTMLDetailsElement) => d.open && d.dataset.closing !== "true";

  for (const d of all) {
    d.querySelector("summary")!.addEventListener("click", (e) => {
      // On a phone its answer opens in the sheet (below/index.ts); until that script is here, in place.
      if (phone.matches) return;
      e.preventDefault();
      const opening = !isOpen(d);
      // At the page's end the page would be pulled up as the list shrinks: hold what it needs.
      if (!opening) {
        const spare = page.scrollHeight - scrollY - innerHeight;
        if (spare < bodyOf(d).offsetHeight) hold(root.offsetHeight - spare);
      }
      foldDetails(d, opening);
    });
  }

  /** A phone's own script opens them in its sheet, where it could come. */
  const elsewhere = () => phone.matches && !("phoneLess" in document.documentElement.dataset);
  const openAt = (hash: string) => {
    if (elsewhere()) return;
    const target = faqTarget(root, hash);
    if (!(target instanceof HTMLDetailsElement)) return;
    settle(bodyOf(target));
    delete target.dataset.closing;
    target.open = true;
  };
  addEventListener("hashchange", () => openAt(location.hash));
  // A link on this page to a question opens its answer as it is clicked, before the browser
  // sets off for it: opened a moment later (on hashchange), it changed the page under the
  // glide, and Firefox's scroll anchoring then shifted the glide's end or stopped it.
  document.addEventListener("click", (e) => openAt(pageHash(e)), true);

  // The index marks the group in view.
  const index = new Map<Element, HTMLAnchorElement>();
  const shown = new Set<Element>();
  function mark() {
    if (phone.matches) return;
    // The first group (in order) that reaches into the reading band.
    const at = [...index.keys()].find((g) => shown.has(g));
    for (const [g, a] of index) {
      if (g === at) a.setAttribute("aria-current", "true");
      else a.removeAttribute("aria-current");
    }
  }
  for (const a of names) {
    const g = document.getElementById(a.hash.slice(1));
    if (g) index.set(g, a);
  }
  if (index.size) {
    const io = new IntersectionObserver(
      (es) => {
        for (const e of es) e.isIntersecting ? shown.add(e.target) : shown.delete(e.target);
        mark();
      },
      { rootMargin: "-30% 0px -55% 0px" },
    );
    for (const g of index.keys()) io.observe(g);
  }
  phone.addEventListener("change", mark);
  mark();
  openAt(location.hash);
}

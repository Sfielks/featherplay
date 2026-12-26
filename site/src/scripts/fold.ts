// Eases a part of the page open or shut by its height (Web Animations, the same in every engine):
// the longer it is the longer it takes, so that a long one is seen to open too, its words coming in
// as the room for them does. Pressed again on its way, it turns round from where it is. Reduced
// motion: at once.
const EASE = "cubic-bezier(0.32, 0.72, 0, 1)";
/** How long for the distance it has to go: 90 px in 260 ms, 800 px in 480. */
const time = (px: number) => Math.min(480, 230 + 0.32 * px);
const reduced = matchMedia("(prefers-reduced-motion: reduce)");

/** Whatever it was doing, no longer. */
export function settle(body: HTMLElement): void {
  for (const a of body.getAnimations({ subtree: true })) a.cancel();
  body.style.overflow = "";
}

/** `body` open or shut. `seen`: it shows now, all of it or on its way. `show` and `hide` are the page's
 *  own switch: called before it opens, and once it has closed. */
export function fold(body: HTMLElement, open: boolean, seen: boolean, show: () => void, hide: () => void): void {
  // (A box of its own keeps its words' fade apart, so its ground doesn't fade with them.)
  const words = body.hasAttribute("data-answer") ? body.firstElementChild! : body;
  const room = () => {
    const { height, paddingBottom } = getComputedStyle(body);
    return { height, paddingBottom };
  };
  const none = { height: "0px", paddingBottom: "0px" };
  const from = seen ? room() : none;
  const opacity = seen ? getComputedStyle(words).opacity : "0";
  settle(body);
  if (open) show();
  if (reduced.matches) return open ? undefined : hide();
  const to = open ? room() : none;
  const duration = time(Math.abs(parseFloat(to.height) - parseFloat(from.height)));
  body.style.overflow = "clip";
  // The words are there before the room is all made, and gone before it has closed on them.
  words.animate([{ opacity }, { opacity: open ? 1 : 0 }], { duration: duration * (open ? 0.7 : 0.45), easing: "ease-out", fill: "both" });
  body.animate([from, to], { duration, easing: EASE, fill: "both" }).onfinish = () => {
    if (!open) hide();
    settle(body);
  };
}

/** A <details>, its last child the part that moves. */
export function foldDetails(d: HTMLDetailsElement, open: boolean): void {
  const seen = d.open;
  const done = () => delete d.dataset.closing;
  if (open) done();
  else d.dataset.closing = "true";
  fold(d.lastElementChild as HTMLElement, open, seen, () => (d.open = true), () => ((d.open = false), done()));
}

/** The headings that open the words under them (the footer's and, on a phone, the home page's), and
 *  the plain <details>. The questions have their own (faq.ts). */
export function bindFolds(): void {
  for (const button of document.querySelectorAll<HTMLButtonElement>(".foot-links button, [data-fold]")) {
    const words = button.closest(".fgroup, .fold")!.lastElementChild as HTMLElement;
    button.onclick = () => {
      const open = button.ariaExpanded !== "true";
      const seen = !open || "folding" in words.dataset;
      // (It stays on the page until it has closed.)
      if (!open) words.dataset.folding = "";
      else delete words.dataset.folding;
      button.ariaExpanded = String(open);
      fold(words, open, seen, () => {}, () => delete words.dataset.folding);
    };
    button.hidden = false;
  }
  document.addEventListener("click", (e) => {
    const d = (e.target as Element).closest?.("summary")?.closest<HTMLDetailsElement>("details:is(.fold, .contents)");
    if (!d) return;
    e.preventDefault();
    foldDetails(d, !d.open || "closing" in d.dataset);
  });
}

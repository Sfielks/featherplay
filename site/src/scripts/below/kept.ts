// What it keeps, on a phone (Kept.astro): five cards in a row, one a swipe, with a pager under them,
// and the three that have something to press.
import type { Player } from "../../demo/player";
import { showStep } from "./outside";

/** A row that hasn't moved for so long has come to rest, for browsers without scrollend. */
const REST_MS = 140;

export function bindKept(player: Player): void {
  const phone = matchMedia("(width < 761px)");
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  const strip = document.querySelector<HTMLElement>("[data-cards]")!;
  const pager = document.querySelector<HTMLElement>("[data-pager]")!;
  const cards = [...strip.children] as HTMLElement[];
  const at = pager.querySelector("[data-turned]")!;
  const turns = [...pager.querySelectorAll<HTMLElement>("[data-turn]")];
  strip.role = "group";
  strip.ariaLabel = "Desktop features";

  let here = -1;
  const stride = () => cards[1].offsetLeft - cards[0].offsetLeft;
  /** The card in view is the one there is: the others are out of reach until they're here. */
  const settle = () => {
    if (!phone.matches) {
      for (const card of cards) card.inert = false;
      here = -1;
      return;
    }
    const now = Math.max(0, Math.min(cards.length - 1, Math.round(strip.scrollLeft / stride()) || 0));
    if (now === here) return;
    here = now;
    // (The focus isn't left in a card that goes.)
    if (cards.some((card, i) => i !== now && card.contains(document.activeElement))) turns[1].focus({ preventScroll: true });
    cards.forEach((card, i) => (card.inert = i !== now));
    at.textContent = `${now + 1} of ${cards.length} · ${cards[now].querySelector("h3")!.textContent}`;
    turns.forEach((b, i) => (b.ariaDisabled = String(now === (i ? cards.length - 1 : 0))));
  };
  let timer = 0;
  strip.addEventListener("scrollend", settle);
  strip.addEventListener(
    "scroll",
    () => {
      clearTimeout(timer);
      timer = window.setTimeout(settle, REST_MS);
    },
    { passive: true },
  );
  for (const b of turns)
    b.addEventListener("click", () => {
      const to = cards[here + Number(b.dataset.turn)];
      if (to) strip.scrollTo({ left: to.offsetLeft - cards[0].offsetLeft, behavior: reduced.matches ? "instant" : "smooth" });
    });
  // A new width: the same card (or, on a desktop, all of them).
  new ResizeObserver(() => {
    if (phone.matches && here > 0) strip.scrollTo({ left: here * stride(), behavior: "instant" });
    settle();
  }).observe(strip.parentElement!);

  const preview = document.querySelector<HTMLElement>("[data-preview]")!;
  const friends = document.querySelector<HTMLElement>("[data-friends]")!;
  preview.addEventListener("click", () => {
    const hidden = friends.toggleAttribute("data-hidden");
    preview.textContent = hidden ? "Show preview" : "Hide preview";
    preview.ariaPressed = String(!hidden);
  });

  const skip = document.querySelector<HTMLElement>("[data-skip]")!;
  const rail = skip.parentElement!.querySelector<HTMLElement>("[data-piece='sponsor']")!;
  let back = 0;
  skip.addEventListener("click", () => {
    clearTimeout(back);
    rail.dataset.hop = "a";
    const head = rail.querySelector<HTMLElement>("[data-sp-head]")!;
    const w = head.parentElement!.clientWidth / 100;
    if (!reduced.matches)
      head.animate(
        [0, 7, 88, 99].map((x, i) => ({ transform: `translateX(${x * w}px)`, offset: [0, 0.18, 0.8, 1][i] })),
        { duration: 1700, easing: "ease-in-out" },
      );
    skip.textContent = "Skipped the talking";
    back = window.setTimeout(() => {
      delete rail.dataset.hop;
      skip.textContent = "Show the skip";
    }, 2100);
  });

  document.querySelector("[data-try-tray]")!.addEventListener("click", () => showStep(player, "tray"));
}

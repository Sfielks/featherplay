// The home page below the opening, on a phone: the four choices under the window, the lines to tap,
// the covers' row, the features' cards and everything that opens in the sheet. Part of the phone's
// own script (phone.ts), which no other screen loads. It binds once; a page turned to a desktop's
// width and back finds each part as it left it.
import { formatTime, type Player } from "../../demo/player";
import { pageHash } from "../anchors";
import { faqTarget } from "../faq";
import { bindOutside, showStep, stepOf, type Step } from "./outside";
import { refreshSegmented } from "../segmented";
import { bindDetails } from "./details";
import { bindKept } from "./kept";
import { bindShare } from "./share";
import { openSheet } from "./sheet";

const phone = matchMedia("(width < 761px)");
const reduced = matchMedia("(prefers-reduced-motion: reduce)");

export function startBelow(player: Player): void {
  bindOutside(player, phone);
  bindShare();
  bindTour(player);
  bindDetails(player);
  bindLines();
  bindCovers(player);
  bindKept(player);
  bindPhoneFaq();
  // Held, a picture of an app offers nothing to save or open.
  document.querySelector("#app")!.addEventListener("contextmenu", (e) => phone.matches && e.preventDefault());
}

/** On a phone, one FAQ group shows at a time and each answer opens in the sheet. */
function bindPhoneFaq(): void {
  const root = document.querySelector<HTMLElement>("[data-faq]");
  if (!root) return;
  const all = [...root.querySelectorAll<HTMLDetailsElement>("details")];
  const names = [...document.querySelectorAll<HTMLAnchorElement>("[data-faq-index] a")];
  /** The group at the end of this link, the one that shows. */
  const pick = (id: string) => {
    for (const a of names) {
      const on = a.hash === `#${id}`;
      a.parentElement!.toggleAttribute("data-picked", on);
      document.getElementById(a.hash.slice(1))?.toggleAttribute("data-picked", on);
      if (phone.matches && on) a.setAttribute("aria-current", "true");
      else a.removeAttribute("aria-current");
    }
  };
  const read = (d: HTMLDetailsElement, from: HTMLElement) =>
    openSheet(from, d.querySelector(".q")!.textContent!, d.querySelector(".answer")!.cloneNode(true));
  /** To a question or a group, from a link on the page (`from`) or as the page lands there. */
  const go = (target: Element, from?: HTMLElement) => {
    const group = target.closest(".faq-group")!;
    if (target === group) {
      pick(group.id);
      return from?.closest("[data-faq-index]") || root.closest("section")!.scrollIntoView();
    }
    const row = target.querySelector("summary")!;
    if (from) return read(target as HTMLDetailsElement, from);
    pick(group.id);
    row.scrollIntoView({ block: "center", behavior: "instant" });
    read(target as HTMLDetailsElement, row);
  };
  const turn = () => {
    pick(names.find((a) => a.parentElement!.hasAttribute("data-picked"))!.hash.slice(1));
    for (const d of all) {
      if (phone.matches) {
        d.open = false;
        d.querySelector("summary")!.setAttribute("aria-haspopup", "dialog");
      } else d.querySelector("summary")!.removeAttribute("aria-haspopup");
    }
  };
  root.addEventListener("click", (e) => {
    if (!phone.matches) return;
    const summary = (e.target as Element).closest<HTMLElement>("summary");
    const d = summary?.closest<HTMLDetailsElement>("details");
    if (!summary || !d) return;
    e.preventDefault();
    read(d, summary);
  });
  document.addEventListener(
    "click",
    (e) => {
      if (!phone.matches) return;
      const target = faqTarget(root, pageHash(e));
      if (!target) return;
      // (Over the place that's being read: the page doesn't move, and has no step back to take.)
      e.preventDefault();
      go(target, (e.target as Element).closest("a")!);
    },
    true,
  );
  addEventListener("hashchange", () => {
    const target = phone.matches ? faqTarget(root, location.hash) : null;
    if (target) go(target);
  });
  phone.addEventListener("change", turn);
  turn();
  const initial = phone.matches ? faqTarget(root, location.hash) : null;
  // (Come at last after it had failed, the page has shown it in place already: journey.ts.)
  if (initial) "phoneLess" in document.documentElement.dataset ? pick(initial.closest(".faq-group")!.id) : go(initial);
}

/** The window under the opening: which of the four it shows, and what that is. */
function bindTour(player: Player): void {
  const box = document.querySelector<HTMLElement>("[data-shape-switch]")!;
  const say = document.querySelector<HTMLElement>("[data-tour-say]")!;
  const radios = [...box.querySelectorAll<HTMLInputElement>("input")];
  // The window takes a moment to draw: a frame after the pill, so the tap is answered at once.
  box.addEventListener("change", (e) => {
    const step = (e.target as HTMLInputElement).value as Step;
    if (phone.matches) requestAnimationFrame(() => setTimeout(() => showStep(player, step)));
  });
  const words: Record<Step, () => string> = {
    narrow: () => "As narrow as 480 px.",
    queue() {
      const i = player.songs.indexOf(player.state.song!) + 1;
      const next = i < player.state.queueEnd && player.songs[i];
      return next ? `Up next · ${next.title}` : "That’s the last song in the queue.";
    },
    lyrics: () => (player.state.song!.lyrics.length ? "The words follow the song." : "This song has no lyrics."),
    tray: () => "In the tray, ready when you are.",
  };
  let shown = "";
  const show = () => {
    const step = stepOf(player.state);
    const key = `${step} ${player.state.song?.id} ${player.state.queueEnd}`;
    if (!phone.matches || !player.state.song || shown === key) return;
    shown = key;
    for (const r of radios) r.checked = r.value === step;
    refreshSegmented(box);
    say.textContent = words[step]();
  };
  player.subscribe(show);
  phone.addEventListener("change", () => {
    shown = "";
    show();
  });
}

/** Each line of the lyric card says when it's sung. */
function bindLines(): void {
  const list = document.querySelector<HTMLElement>("#lyrics [data-lc-lines]")!;
  const name = () => {
    const lines = [...list.querySelectorAll<HTMLElement>(".lc-line")];
    lines.forEach((line) => {
      if (!phone.matches) {
        line.removeAttribute("aria-label");
        return;
      }
      line.dataset.time ??= formatTime(Number(line.dataset.at));
      line.ariaLabel ??= `Play from ${line.dataset.time}, ${line.textContent!.trim().replace(/\s+/g, " ")}`;
    });
  };
  new MutationObserver(name).observe(list, { childList: true });
  phone.addEventListener("change", name);
  name();
}

/** The song's cover in the middle of its row. */
function bindCovers(player: Player): void {
  const row = document.querySelector<HTMLElement>("[data-covers]")!;
  let cover: string | undefined;
  const centre = (behavior: ScrollBehavior) => {
    const at = row.querySelector<HTMLElement>("label:has(:checked)");
    if (phone.matches && at) row.scrollTo({ left: at.offsetLeft - (row.clientWidth - at.offsetWidth) / 2, behavior });
  };
  player.subscribe((s) => {
    if (s.song?.cover === cover) return;
    const first = cover === undefined;
    cover = s.song?.cover;
    // (Once the row has its new choice: customise.ts.)
    requestAnimationFrame(() => centre(first || reduced.matches ? "instant" : "smooth"));
  });
  phone.addEventListener("change", () => centre("instant"));
}

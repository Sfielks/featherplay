import type { Player } from "../demo/player";

// Keep normal scrolling outside the player. Inside a record row,
// move the focus without starting audio. Enter or Space plays the choice.
export function bindKeys(player: Player) {
  const panel = document.querySelector<HTMLDialogElement>("#keys")!;
  const entry = document.querySelector<HTMLButtonElement>("[data-keys]")!;
  const enabled = panel.querySelector("input")!;
  const picks = [...document.querySelectorAll<HTMLButtonElement>(".pick")];
  const jump = [...panel.querySelectorAll<HTMLAnchorElement>("[data-jump-key]")];
  for (const link of jump) link.onclick = () => panel.close();
  const store = "fp-keys";
  try {
    enabled.checked = localStorage.getItem(store) !== "off";
  } catch { /* Storage is optional. */ }
  enabled.onchange = () => {
    try {
      if (enabled.checked) localStorage.removeItem(store);
      else localStorage.setItem(store, "off");
    } catch { /* Keep the choice for this page. */ }
  };
  entry.hidden = false;
  entry.onclick = () => panel.showModal();
  document.addEventListener("keydown", (e) => {
    const el = e.target as HTMLElement;
    if (!(el instanceof Element) || e.defaultPrevented || e.isComposing || e.ctrlKey || e.altKey || e.metaKey || (e.shiftKey && e.key !== "?")
        || el.isContentEditable || el.closest("input, textarea, select, [role=slider], [role=tablist], [role=radiogroup], [popover], dialog")
        || document.querySelector("dialog[open], [popover]:popover-open:not([data-story])")) return;
    if (e.key === "Tab") document.documentElement.setAttribute("data-keyboard", "");
    const row = el.closest(".picks, [data-shelf]");
    const arrow = e.key === "ArrowLeft" || e.key === "ArrowRight";
    if (enabled.checked && arrow && !row && (el === document.body || el.matches("main, #top")) && scrollY === 0) {
      picks.find(pick => pick.hasAttribute("aria-current"))?.focus();
      e.preventDefault();
      return;
    }
    if (row && arrow) {
      const buttons = [...row.querySelectorAll("button")];
      const i = buttons.indexOf(el as HTMLButtonElement);
      buttons[(i + (e.key === "ArrowLeft" ? -1 : 1) + buttons.length) % buttons.length].focus();
      e.preventDefault();
      return;
    }
    if (!enabled.checked || e.repeat) return;
    const k = e.key.toLowerCase();
    if (k === "?") panel.showModal();
    else if (k === "p") player.toggle();
    else if (k === "m") player.toggleMute();
    else if (picks[Number(k) - 1]) {
      picks[Number(k) - 1].click();
      // Keep the keyboard label with the chosen record in either row.
      row?.querySelector<HTMLButtonElement>("[aria-current=true]")?.focus({ preventScroll: true });
    } else {
      const link = jump.find(a => a.dataset.jumpKey === k.toUpperCase());
      if (!link || (k === "t" && !document.documentElement.hasAttribute("data-story"))) return;
      link.click();
    }
    e.preventDefault();
  });
}

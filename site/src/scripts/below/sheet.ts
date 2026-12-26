// The sheet a phone reads the details in (Detail.astro, phone.css): one dialog, filled as it's
// opened. Escape, a press outside, Close and a pull on its header close it, and the focus goes back
// to what opened it.

/** Pulled this far down, it closes. */
const PULL = 54;
const phone = matchMedia("(width < 761px)");
const reduced = matchMedia("(prefers-reduced-motion: reduce)");
let sheet: HTMLDialogElement | null = null;
let body: HTMLElement;
let title: HTMLElement;
let opener: HTMLElement | null = null;

let leaving: Animation | undefined;

/** Down and away, from where a finger left it. */
export function closeSheet(): void {
  if (!sheet?.open || leaving) return;
  if (reduced.matches || !phone.matches) return closed();
  sheet.dataset.closing = "";
  leaving = sheet.animate({ translate: [sheet.style.translate || "0 0", "0 100%"] }, { duration: 245, easing: "cubic-bezier(.36, 0, .79, .43)", fill: "forwards" });
  leaving.onfinish = closed;
}

function closed(): void {
  if (!sheet?.open) return;
  sheet.close();
  leaving?.cancel();
  leaving = undefined;
  delete sheet.dataset.closing;
  sheet.style.translate = "";
  // (The opener may be gone, turned to a desktop's width or for a song without lyrics: then its
  // section's heading.)
  const visible = opener?.checkVisibility?.({ visibilityProperty: true })
    ?? (opener?.offsetWidth && getComputedStyle(opener).visibility === "visible");
  const back = visible ? opener : opener?.closest("section")?.querySelector<HTMLElement>("h2");
  if (back && back !== opener) back.tabIndex = -1;
  back?.focus({ preventScroll: true });
  body.replaceChildren();
}

/** Opens it over the page, from `from`, on its heading. */
export function openSheet(from: HTMLElement, name: string, ...content: Node[]): void {
  sheet ??= bind();
  if (leaving) closed();
  opener = from;
  title.textContent = name;
  body.replaceChildren(...content);
  if (!sheet.open) {
    sheet.showModal();
    if (!reduced.matches) sheet.animate({ translate: ["0 100%", "0 0"] }, { duration: 295, easing: "cubic-bezier(.2, .82, .22, 1)" });
  }
  body.scrollTop = 0;
  title.focus({ preventScroll: true });
}

function bind(): HTMLDialogElement {
  const dialog = document.querySelector<HTMLDialogElement>("[data-detail-sheet]")!;
  const head = dialog.querySelector<HTMLElement>("header")!;
  body = dialog.querySelector<HTMLElement>(".detail-body")!;
  title = dialog.querySelector<HTMLElement>("h2")!;
  dialog.querySelector("[data-detail-close]")!.addEventListener("click", closeSheet);
  dialog.addEventListener("cancel", (e) => {
    e.preventDefault();
    closeSheet();
  });
  dialog.addEventListener("click", (e) => {
    if (e.target === dialog && e.clientY < dialog.getBoundingClientRect().top) closeSheet();
  });
  let finger: { id: number; y: number; pulled: number } | null = null;
  head.addEventListener("pointerdown", (e) => {
    if (leaving || !e.isPrimary || e.button || (e.target as Element).closest("button")) return;
    finger = { id: e.pointerId, y: e.clientY, pulled: 0 };
    head.setPointerCapture(e.pointerId);
  });
  head.addEventListener("pointermove", (e) => {
    if (finger?.id !== e.pointerId) return;
    finger.pulled = Math.max(0, e.clientY - finger.y);
    if (!reduced.matches) dialog.style.translate = `0 ${finger.pulled}px`;
  });
  for (const end of ["pointerup", "pointercancel"] as const)
    head.addEventListener(end, (e) => {
      if (finger?.id !== e.pointerId) return;
      const { pulled } = finger;
      finger = null;
      if (end === "pointerup" && pulled >= PULL) return closeSheet();
      dialog.style.translate = "";
      if (pulled && !reduced.matches) dialog.animate({ translate: [`0 ${pulled}px`, "0 0"] }, { duration: 170, easing: "ease-out" });
    });
  phone.addEventListener("change", () => !phone.matches && closed());
  return dialog;
}

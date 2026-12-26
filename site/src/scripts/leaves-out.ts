// What featherplay leaves out (LeavesOut.astro).
export function bindLeavesOut(): void {
  // Each of the three lights its files in Pear's folder: while pointed at (a mouse or a pen) or focused, for a look; pressed (clicked, tapped, Enter
  // or Space), it stays chosen until another is. The section names the group lit (data-lit);
  // CSS does the rest. Without script the cards are plain notes to read and every file shows
  // alike: they become buttons here.
  const out = document.querySelector<HTMLElement>("[data-out]");
  if (out) {
    // Each one's word becomes its button, which covers the whole note (CSS): named by the
    // word, described by its sentence and its files.
    const cards = [...out.querySelectorAll<HTMLElement>("[data-note-for]")].map((card) => {
      const g = card.dataset.noteFor!;
      const top = card.querySelector<HTMLElement>(".card-top")!;
      const b = document.createElement("button");
      // Every attribute (the class, the styles' scope).
      for (const a of top.attributes) b.setAttribute(a.name, a.value);
      b.type = "button";
      b.dataset.group = g;
      b.setAttribute("aria-describedby", `out-${g}-why out-${g}-which`);
      b.setAttribute("aria-pressed", String(g === "chromium"));
      b.append(...top.childNodes);
      top.replaceWith(b);
      card.classList.add("live");
      return b;
    });
    out.dataset.lit = "chromium";
    const pressed = () => cards.find((n) => n.getAttribute("aria-pressed") === "true")?.dataset.group ?? "";
    const light = (g: string) => (out.dataset.lit = g);
    for (const n of cards) {
      const g = n.dataset.group!;
      // A finger's touch is a press, not a look (its leave comes before its click).
      n.addEventListener("pointerenter", (e) => e.pointerType !== "touch" && light(g));
      n.addEventListener("pointerleave", (e) => e.pointerType !== "touch" && light(pressed()));
      n.addEventListener("focus", () => light(g));
      n.addEventListener("blur", () => light(pressed()));
      n.addEventListener("click", () => {
        for (const o of cards) o.setAttribute("aria-pressed", String(o === n));
        light(g);
      });
    }
  }
}

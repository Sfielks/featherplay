// The measurements (Numbers.astro): the bars drawn once in view, and the table's other rows.
export function bindNumbers(): void {
  // Animate only the ink. The measurements and their scale are always present.
  const chart = document.querySelector<HTMLElement>(".lm-rows")!;
  const reveal = new IntersectionObserver(([entry]) => {
    // When arriving from below the reader has already passed these bars.
    if (!entry.isIntersecting) {
      chart.toggleAttribute("data-waiting", entry.boundingClientRect.top > 0);
      chart.removeAttribute("data-drawn");
    } else if (entry.intersectionRatio >= .12 && chart.hasAttribute("data-waiting")) {
      chart.removeAttribute("data-waiting");
      chart.setAttribute("data-drawn", "");
    }
  }, { threshold: [0, .12] });
  reveal.observe(chart);
  // Keep the entire table readable without JavaScript.
  const tbl = document.querySelector<HTMLElement>(".sec-numbers .tbl");
  const all = document.querySelector<HTMLButtonElement>("[data-all-rows]");
  if (tbl && all) {
    const words = all.querySelector("[data-all-label]")!;
    const label = words.textContent;
    all.addEventListener("click", () => {
      // (A phone's opens the sheet: below/details.ts.)
      if (matchMedia("(width < 761px)").matches) return;
      const open = !tbl.hasAttribute("data-all");
      tbl.toggleAttribute("data-all", open);
      all.setAttribute("aria-expanded", String(open));
      words.textContent = open ? "Fewer measurements" : label;
    });
  }
}

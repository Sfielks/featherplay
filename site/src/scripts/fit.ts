// The window in Make it yours (Yours.astro).
export function fitYours(): void {
  // The window at its actual size where it fits; narrower, the same window scaled to fit (a
  // transform: the app keeps its own layout).
  const stage = document.querySelector<HTMLElement>("[data-yours-stage]");
  const fit = document.querySelector<HTMLElement>("[data-yours-fit]");
  if (stage && fit) {
    new ResizeObserver(([e]) => {
      const room = e.contentBoxSize?.[0]?.inlineSize ?? stage.clientWidth;
      const k = Math.min(1, room / 480);
      fit.style.setProperty("--k", k.toFixed(4));
      fit.toggleAttribute("data-fit", true);
      // Its note says "actual size" only while it is.
      stage.toggleAttribute("data-actual", k >= 1);
    }).observe(stage);
  }
}

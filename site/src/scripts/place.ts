// The place below the opening when a screen is turned from a phone's layout to a desktop's or back:
// the same section, as far into it. The two pages differ in length, and a browser only keeps how far
// down the page was, or cuts that to the shorter page's end. (In the opening: journey.ts.)

/** A page that hasn't moved for so long is being read. */
const REST_MS = 120;

export function keepPlace(): void {
  const parts = [...document.querySelectorAll<HTMLElement>("main > section:not([data-opening]), body > footer")];
  /** The section at the reading line: its top if that's on the screen, else how much of it is above. */
  let at: { part: HTMLElement; top: number; gone: number } | null = null;
  let timer = 0;
  let turning = false;
  const line = () => innerHeight * 0.3;
  const read = () => {
    const part = parts.findLast((p) => p.getBoundingClientRect().top <= line());
    if (!part) return (at = null);
    const { top, height } = part.getBoundingClientRect();
    at = { part, top, gone: -top / height };
  };
  const back = () => {
    if (!at) return;
    const { top, height } = at.part.getBoundingClientRect();
    scrollBy({ top: top - (at.top >= -1 ? Math.min(at.top, line()) : -at.gone * height), behavior: "instant" });
  };
  addEventListener(
    "scroll",
    () => {
      if (turning) return;
      clearTimeout(timer);
      timer = window.setTimeout(read, REST_MS);
    },
    { passive: true },
  );
  matchMedia("(width < 761px)").addEventListener("change", () => {
    clearTimeout(timer);
    turning = true;
    // Once the opening has its new length, and again as the app's window has its size.
    requestAnimationFrame(() => {
      back();
      requestAnimationFrame(() => {
        back();
        turning = false;
      });
    });
  });
}

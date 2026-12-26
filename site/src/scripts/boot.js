// Base.astro loads this blocking script verbatim before first paint.
(() => {
  const root = document.documentElement;
  const app = root.hasAttribute("data-app");
  let t;
  try {
    t = localStorage.getItem("fp-theme");
  } catch (e) {}
  // (Its button's icon is the choice made: none is auto.)
  if (t === "dark" || t === "light") root.dataset.choice = t;
  else t = matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
  root.dataset.theme = t;
  root.classList.add("js", "booting");
  // A script of the page that can't come: a phone shows in place what its sheet would (`data-phone-less`).
  addEventListener("error", (e) => e.target.src && e.target.type === "module" && (root.dataset.phoneLess = ""), true);

  const afterPaint = (fn) => requestAnimationFrame(() => requestAnimationFrame(fn));
  addEventListener("DOMContentLoaded", () => afterPaint(() => root.classList.remove("booting")));

  // Wait for the bar's measured state when landing below the opening.
  let again;
  try {
    const nav = performance.getEntriesByType("navigation")[0];
    again = nav && (nav.type === "reload" || nav.type === "back_forward");
    const hash = location.hash.slice(1);
    let left = 0;
    try {
      left = Number(sessionStorage.getItem("fp-y:" + location.pathname)) || 0;
    } catch (e) {}
    if (again) root.dataset.again = "";
    if ((!again && hash && hash !== "top") || (again && left > 0)) root.dataset.landAway = "";
    // WebKit can shift the scroll position when deferred sections gain their real heights.
    const ua = navigator.userAgent;
    const webkit = /AppleWebKit/.test(ua) && !/Chrome|Chromium|Edg|OPR/.test(ua);
    if (app && !again && !(hash && hash !== "top") && !webkit) root.classList.add("split");
  } catch (e) {}

  // Chrome reports x86_64 on Linux ARM, so check the platform too.
  try {
    const ua = navigator.userAgent;
    const arch = (navigator.platform || "") + " " + ua;
    let os = "";
    if (/Windows NT/.test(ua) && !/Windows Phone|Xbox/.test(ua)) os = "windows";
    else if (/Linux/.test(ua) && !/Android|CrOS/.test(ua))
      os = /aarch64|arm64/i.test(arch) ? "linux-arm" : /x86_64|amd64/i.test(arch) || !/arm|i[3-6]86/i.test(arch) ? "linux" : "";
    // A phone or a tablet, however wide its screen: the download passes the link on first. (An iPad says it's a Mac.)
    if (/Android|iPhone|iPad|iPod/.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1)) root.dataset.handheld = "";
    if (os) {
      root.dataset.os = os;
      addEventListener("DOMContentLoaded", () => {
        for (const get of document.querySelectorAll("[data-get-" + os + "]")) get.setAttribute("href", get.getAttribute("data-get-" + os));
      });
    }
  } catch (e) {}

  if (!app) return;

  // Warm the player fonts now to save a system font lookup during layout.
  try {
    const c = document.createElement("canvas").getContext("2d");
    for (const w of [400, 600, 700]) {
      c.font = w + ' 12px "Segoe UI Variable Text", "Segoe UI", system-ui';
      c.measureText("featherplay 0:00");
    }
  } catch (e) {}

  // Reserve the journey's height too: its stage is pinned where it can move and be drawn, and where a
  // phone's screen has the room (journey.ts keeps to the same): between what the system covers.
  const roomy = () => {
    // At 360 px the widest row of covers just clears the navigation.
    if (!matchMedia("(width < 761px)").matches) return matchMedia("(height >= 360px)").matches;
    const probe = root.appendChild(document.createElement("i"));
    probe.style.cssText = "position:fixed;inset:0 0 auto;height:calc(100svh - env(safe-area-inset-top,0px) - max(12px,env(safe-area-inset-bottom,0px) - (100lvh - 100svh)))";
    const { offsetWidth: w, offsetHeight: h } = probe;
    probe.remove();
    return h >= Math.max(584, 0.76 * w + 291, 1.25 * w - 12);
  };
  // A page left while it was the plain one, its scene having failed (journey.ts), comes back as that: the
  // browser returns to the same place, which on the longer page is another stop. A new visit tries again.
  try {
    if (!again) sessionStorage.removeItem("fp-plain");
    else if (sessionStorage.getItem("fp-plain")) root.dataset.plain = "";
  } catch (e) {}
  if (
    !("plain" in root.dataset) &&
    "WebGL2RenderingContext" in window &&
    matchMedia("(prefers-reduced-motion: no-preference)").matches &&
    roomy()
  )
    root.dataset.journey = "";
  // Such a page keeps the first screen of the pinned one on an upright phone (phone.css).
  const hold = () => matchMedia("(width < 761px)").matches && (root.dataset.held = "");
  if ("plain" in root.dataset && roomy()) hold();
  // Whether the first action on a phone shares the link or copies it.
  if (navigator.share) root.dataset.share = "";

  // Reserve the story's height. Restore the static view if the player scripts fail.
  if (matchMedia("(min-width: 761px) and (min-height: 600px) and (prefers-reduced-motion: no-preference)").matches)
    root.dataset.story = "";
  else root.dataset.shapes = "";
  const checkStory = () => {
    if ("journey" in root.dataset && !root.hasAttribute("data-journey-live")) {
      hold();
      delete root.dataset.journey;
    }
    const win = document.querySelector("[data-window]");
    const first = document.querySelector("[data-first]");
    const ran = (!win || win.classList.contains("placed")) && (!first || first.hasAttribute("data-shown"));
    if (!win || !ran || !root.hasAttribute("data-story-live")) delete root.dataset.story;
    if (!ran) {
      root.classList.remove("js", "split");
      delete root.dataset.shapes;
    }
  };
  // (The desktop's own script comes after the page's: home.ts says when.)
  const whenStarted = () => (root.hasAttribute("data-starting") ? addEventListener("started", checkStory, { once: true }) : checkStory());
  addEventListener("load", () => afterPaint(() => setTimeout(whenStarted, 0)));
})();

// Base.astro loads this blocking script verbatim before first paint.
(() => {
  const root = document.documentElement;
  const app = root.hasAttribute("data-app");
  let t;
  try {
    t = localStorage.getItem("fp-theme");
  } catch (e) {}
  if (t !== "dark" && t !== "light") t = matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
  root.dataset.theme = t;
  root.classList.add("js", "booting");

  const afterPaint = (fn) => requestAnimationFrame(() => requestAnimationFrame(fn));
  addEventListener("DOMContentLoaded", () => afterPaint(() => root.classList.remove("booting")));

  // Wait for the bar's measured state when landing below the opening.
  try {
    const nav = performance.getEntriesByType("navigation")[0];
    const again = nav && (nav.type === "reload" || nav.type === "back_forward");
    const hash = location.hash.slice(1);
    let left = 0;
    try {
      left = Number(sessionStorage.getItem("fp-y:" + location.pathname)) || 0;
    } catch (e) {}
    if ((!again && hash && hash !== "top") || (again && left > 8)) root.dataset.landAway = "";
    // WebKit can shift the scroll position when deferred sections gain their real heights.
    const ua = navigator.userAgent;
    const webkit = /AppleWebKit/.test(ua) && !/Chrome|Chromium|Edg|OPR/.test(ua);
    if (app && !again && !(hash && hash !== "top") && !webkit) root.classList.add("split");
  } catch (e) {}

  if (!app) return;
  // Chrome reports x86_64 on Linux ARM, so check the platform too.
  try {
    const ua = navigator.userAgent;
    const arch = (navigator.platform || "") + " " + ua;
    let os = "";
    if (/Windows NT/.test(ua) && !/Windows Phone|Xbox/.test(ua)) os = "windows";
    else if (/Linux/.test(ua) && !/Android|CrOS/.test(ua))
      os = /aarch64|arm64/i.test(arch) ? "linux-arm" : /x86_64|amd64/i.test(arch) || !/arm|i[3-6]86/i.test(arch) ? "linux" : "";
    if (os) {
      root.dataset.os = os;
      addEventListener("DOMContentLoaded", () => {
        const get = document.querySelector("[data-get-" + os + "]");
        if (get) get.setAttribute("href", get.getAttribute("data-get-" + os));
      });
    }
  } catch (e) {}

  // Warm the player fonts now to save a system font lookup during layout.
  try {
    const c = document.createElement("canvas").getContext("2d");
    for (const w of [400, 600, 700]) {
      c.font = w + ' 12px "Segoe UI Variable Text", "Segoe UI", system-ui';
      c.measureText("featherplay 0:00");
    }
  } catch (e) {}

  // Reserve the story's height. Restore the static view if the player scripts fail.
  if (matchMedia("(min-width: 761px) and (min-height: 600px) and (prefers-reduced-motion: no-preference)").matches)
    root.dataset.story = "";
  else root.dataset.shapes = "";
  const checkStory = () => {
    const win = document.querySelector("[data-window]");
    const first = document.querySelector("[data-first]");
    const ran = (!win || win.classList.contains("placed")) && (!first || first.hasAttribute("data-shown"));
    if (!win || !ran || !root.hasAttribute("data-story-live")) delete root.dataset.story;
    if (!ran) {
      root.classList.remove("js", "split");
      delete root.dataset.shapes;
    }
  };
  addEventListener("load", () => afterPaint(() => setTimeout(checkStory, 0)));
})();

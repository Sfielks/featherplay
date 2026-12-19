import { bindKeys } from "./keys";
import { bindHandoff } from "./handoff";
import { songs, type Song } from "../data/songs";
import { formatTime, lineNow, moving, type Player, type PlayerState } from "../demo/player";
import { lineItems, markLines } from "../demo/lyric-lines";

export function bindOpening(player: Player) {
  const opening = document.querySelector<HTMLElement>("[data-opening]");
  if (!opening) return;
  const get = <T extends HTMLElement = HTMLElement>(selector: string) => opening.querySelector<T>(selector)!;
  const art = get(".record-art");
  const stack = get(".jackets");
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  const folio = get(".folio");
  const verse = get(".verse");
  const words = get("ol");
  const flip = get(".flip");
  const cover = get<HTMLButtonElement>(".cover-switch");
  const toggle = get<HTMLButtonElement>(".words-toggle");
  const slider = get<HTMLInputElement>(".scrub input");
  const deck = get(".deck");
  const picks = [...opening.querySelectorAll<HTMLElement>(".pick")];
  const jackets = [...opening.querySelectorAll<HTMLElement>(".jacket")];
  const uses = opening.querySelectorAll("use");
  for (const el of [get(".picks"), art, deck]) el.inert = false;

  bindHandoff(opening);
  bindKeys(player);

  const ease = "cubic-bezier(.22, 1, .36, 1)";
  // Deal the sleeves once, keeping the controls and their hit areas in place.
  if (!document.documentElement.hasAttribute("data-land-away") && scrollY <= 4 && !reduced.matches) {
    const arrival = [
      get(".rack").animate([{ transform: "translateY(12px) rotate(3deg) scale(.97)" }, { transform: "none" }], {
        duration: 580, easing: ease,
      }),
      get("h1 svg").animate([{ clipPath: "inset(0 100% 0 0)" }, { clipPath: "inset(0)" }], {
        duration: 360, delay: 120, easing: ease, fill: "backwards",
      }),
      ...picks.map((p, i) => p.querySelector("img")!.animate(
        [{ opacity: .6, translate: "0 6px" }, { opacity: 1, translate: "0 0" }],
        { duration: 340, delay: i * 36, easing: ease, fill: "backwards" },
      )),
    ];
    addEventListener("scroll", () => arrival.forEach((a) => a.cancel()), { once: true, passive: true });
  }

  // Playback opens the lyric sheet once. A manual choice survives pauses and track changes.
  let lyrics = false;
  let manual = false;
  let song: Song | null = null;
  let line = -2;
  let second = -1;
  let playing = false;
  let turning = false;
  let tabStop: HTMLButtonElement | null = null;
  const centre = (item: HTMLElement | null) => {
    if (!item) return;
    // The centred lyric is the single Tab stop in a list of seek buttons.
    const button = item.querySelector("button");
    if (button !== tabStop) {
      if (tabStop) tabStop.tabIndex = -1;
      if (button) button.tabIndex = 0;
      tabStop = button;
    }
    words.style.transform = `translateY(-${item.offsetTop + item.offsetHeight / 2}px)`;
  };
  function follow() {
    const focused = words.querySelector<HTMLElement>(".record-line:focus-visible");
    centre(focused?.parentElement ?? words.children[Math.max(0, line)] as HTMLElement);
  }
  new ResizeObserver(follow).observe(words);
  function show() {
    const open = lyrics && !!song?.lyrics.length;
    const entering = verse.inert || line === -2;
    const hadFocus = (open ? folio : verse).contains(document.activeElement) || document.activeElement === flip;
    opening!.toggleAttribute("data-words", open);
    folio.inert = open;
    verse.inert = !open;
    cover.disabled = toggle.disabled = !song?.lyrics.length;
    toggle.title = toggle.disabled ? "No synced lyrics on this track" : open ? "Show sleeves" : "Show lyrics";
    cover.title = toggle.title;
    flip.textContent = toggle.title;
    flip.toggleAttribute("data-return", manual && !open && !toggle.disabled);
    for (const button of [cover, toggle]) button.setAttribute("aria-label", toggle.title);
    if (hadFocus) {
      const target = open || flip.hasAttribute("data-return") ? flip : get(".pick[aria-current]");
      target.focus({ preventScroll: true });
    }
    if (open && song) {
      line = lineNow(player.state);
      if (!words.childElementCount) {
        const items = lineItems(song, { className: "record-line" });
        for (const item of items) item.querySelector("button")!.tabIndex = -1;
        words.replaceChildren(...items);
      }
      markLines(words, ".record-line", line);
      follow();
      // The sheet fades in already on the sung line. Tabbing into it while
      // the list is still far below the fold would scroll the entire page.
      if (entering) for (const move of words.getAnimations()) move.finish();
    }
  }
  flip.onclick = cover.onclick = toggle.onclick = () => {
    manual = true;
    lyrics = !lyrics;
    show();
  };
  words.addEventListener("keydown", (e) => {
    if (e.isComposing || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
    e.preventDefault();
    const item = (e.target as HTMLElement).parentElement!;
    const next = e.key === "ArrowUp" ? item.previousElementSibling : item.nextElementSibling;
    next?.querySelector("button")?.focus({ preventScroll: true });
  });
  // A pointer press must leave the line under the pointer until the click arrives.
  words.addEventListener("focusin", (e) => {
    const button = e.target as HTMLElement;
    if (button.matches(":focus-visible")) centre(button.parentElement);
  });
  words.addEventListener("focusout", (e) => {
    if (!words.contains(e.relatedTarget as Node | null)) follow();
  });
  words.addEventListener("click", (e) => {
    const target = (e.target as Element).closest<HTMLElement>("[data-at]");
    if (!target) return;
    player.seek(Number(target.dataset.at));
    if (!player.state.playing) player.resume();
  });
  slider.addEventListener("input", () => player.seek(slider.valueAsNumber));

  // Vertical gestures stay with the page. A horizontal flick selects the adjacent record.
  let start: number | null = null;
  art.addEventListener("pointerdown", (e) => {
    if (e.pointerType === "touch" && e.isPrimary) start = e.clientX;
  });
  art.addEventListener("pointermove", (e) => {
    if (start === null || !e.isPrimary || reduced.matches || folio.inert) return;
    const dx = Math.max(-100, Math.min(100, e.clientX - start));
    stack.toggleAttribute("data-pull", true);
    stack.style.translate = dx * .36 + "px";
    stack.style.rotate = dx * .06 + "deg";
  });
  const release = () => {
    start = null;
    stack.removeAttribute("data-pull");
    stack.style.translate = stack.style.rotate = "";
  };
  art.addEventListener("pointercancel", release);
  art.addEventListener("pointerup", (e) => {
    if (start === null || !e.isPrimary || !song) return;
    const dx = e.clientX - start;
    release();
    if (Math.abs(dx) < 44) return;
    const index = (songs.indexOf(song) + (dx < 0 ? 1 : -1) + songs.length) % songs.length;
    player.play(songs[index].id);
  });
  const targets = [art, deck];
  let dragged = "";
  for (const pick of picks) {
    pick.ondragstart = (e) => {
      dragged = pick.dataset.song!;
      pick.setAttribute("data-lift", "");
      e.dataTransfer?.setData("text/plain", dragged);
    };
    pick.ondragend = () => {
      dragged = "";
      pick.removeAttribute("data-lift");
      targets.forEach((el) => el.removeAttribute("data-drop"));
    };
  }
  for (const target of targets) {
    target.ondragover = (e) => {
      if (!dragged) return;
      e.preventDefault();
      target.toggleAttribute("data-drop", true);
    };
    target.ondragleave = (e) => {
      if (!target.contains(e.relatedTarget as Node | null)) target.removeAttribute("data-drop");
    };
    target.ondrop = (e) => {
      if (!dragged) return;
      e.preventDefault();
      player.play(dragged);
    };
  }

  let leaving: Animation | undefined;
  const render = (s: PlayerState) => {
    if (!s.song) return;
    const changed = song !== s.song;
    if (changed) {
      const previous = song ? songs.indexOf(song) : -1;
      const old = jackets[previous];
      song = s.song;
      const index = songs.indexOf(song);
      leaving?.cancel();
      // Keep the outgoing sleeve in front just long enough to uncover the
      // next one. When stepping backwards it already slides into the stack.
      if (old && !reduced.matches && !folio.inert && !opening.hasAttribute("data-away")
          && (previous - index + songs.length) % songs.length > 2) {
        leaving = old.animate([
          { transform: getComputedStyle(old).transform, opacity: 1, visibility: "visible", pointerEvents: "none", zIndex: 4 },
          { transform: "translate(-18%, 9%) rotate(-17deg)", opacity: 0, visibility: "visible", pointerEvents: "none", zIndex: 4 },
        ], { duration: 360, easing: ease });
      }
      picks.forEach((p, i) => {
        if (i === index) p.setAttribute("aria-current", "true");
        else p.removeAttribute("aria-current");
        jackets[i].dataset.place = String((i - index + songs.length) % songs.length);
      });
      for (const use of uses) use.setAttribute("href", "#wave-" + song.id);
      slider.max = String(song.durationMs);
      if (words.contains(document.activeElement)) get(".pick[aria-current]").focus({ preventScroll: true });
      tabStop = null;
      words.replaceChildren();
      line = -2;
      second = -1;
    }
    if (changed || playing !== s.playing) {
      playing = s.playing;
      if (playing && !manual) lyrics = true;
      show();
    }
    if (turning !== moving(s)) {
      turning = moving(s);
      opening.toggleAttribute("data-turning", turning);
    }
    // The player keeps its clock. Refresh the scrubber and lyric position
    // when the section comes back, even if the song paused while away.
    if (opening.hasAttribute("data-away")) return;
    const now = Math.floor(s.positionMs / 1000);
    if (now !== second) {
      second = now;
      slider.value = String(s.positionMs);
      slider.setAttribute("aria-valuetext", formatTime(s.positionMs));
      slider.parentElement!.style.setProperty("--played", (100 * s.positionMs) / s.song.durationMs + "%");
    }
    const at = lineNow(s);
    if (line === at || verse.inert) return;
    line = at;
    markLines(words, ".record-line", line);
    follow();
  };
  player.subscribe(render);
  new MutationObserver(() => {
    if (!opening.hasAttribute("data-away")) {
      render(player.state);
      for (const move of words.getAnimations()) move.finish();
    }
  }).observe(opening, { attributeFilter: ["data-away"] });
}

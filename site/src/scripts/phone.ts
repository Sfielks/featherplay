// The opening's player on a phone (Journey.astro, src/styles/phone.css): the sheet that rises from
// the dock, the row of covers, and the lines being sung. Loaded by journey.ts under 761 px only, so
// no other screen fetches it. There is one player: what's here reads it and drives it, and the
// buttons with a data-do need nothing from here (src/demo/bind-pieces.ts).
import { formatTime, lineNow, moving } from "../demo/player";
import { startBelow } from "./below";
import type { OnPhone } from "./journey";
import { GROUND, currentTheme } from "./theme";

/** Let go this far down, in parts of the sheet's height, it closes. So does a flick: this far in px,
 *  this fast in px a ms. */
const PULL = 0.22;
const FLICK = { px: 42, speed: 0.65 };
/** A row that hasn't moved for so long has come to rest, for browsers without scrollend. */
const REST_MS = 145;
/** The covers repeated at either end of a row. */
const COPIES = 2;
/** A line longer than this has a smaller size. */
const LONG = 38;

let bound = false;

export function bindPhone({ section, player, live, stop, draw }: OnPhone): void {
  if (bound) return;
  bound = true;
  const root = document.documentElement;
  startBelow(player);
  const s = player.state;
  const phone = matchMedia("(width < 761px)");
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  const get = <T extends Element = HTMLElement>(selector: string) => section.querySelector<T>(selector)!;
  const sheet = get<HTMLDialogElement>("#player");
  const credits = get<HTMLDialogElement>("#player-credit");
  const bar = document.querySelector<HTMLElement>("[data-site-bar]")!;
  const stage = get(".j-stage");
  const songs = player.songs;
  const index = () => songs.indexOf(s.song!);

  // ---- A finger or the keys ----
  // Which was used last: after a tap nothing is ringed (phone.css). And Safari shows a press (:active)
  // only on a page that listens for touches.
  addEventListener("pointerdown", () => (root.dataset.hand = ""), { capture: true, passive: true });
  addEventListener("keydown", () => delete root.dataset.hand, true);
  document.addEventListener("touchstart", () => {}, { passive: true });

  // ---- The covers: one row, one song a swipe, round and round ----
  // The browser scrolls it and snaps it. Once it rests, the cover in the middle is the song, and it
  // goes on playing or stays paused, as it was. Copies of the last two covers stand before the first
  // and of the first two after the last, so a cover always has its neighbours, a copy too; the row
  // goes from a copy to the cover itself without a move to be seen.
  const row = get(".crate .reel");
  const reels = [row, get(".sheet .reel")];
  reels[1].append(...[...row.children].map((b) => b.cloneNode(true)));
  for (const img of reels[1].querySelectorAll("img")) img.loading = "eager";
  for (const reel of reels) {
    const copies = [...reel.children].map((b) => b.cloneNode(true) as HTMLElement);
    for (const copy of copies) {
      copy.tabIndex = -1;
      copy.ariaHidden = "true";
      copy.removeAttribute("aria-pressed");
    }
    reel.prepend(...copies.slice(-COPIES));
    reel.append(...copies.slice(0, COPIES));
  }
  const stride = (reel: HTMLElement) => (reel.children[1] as HTMLElement).offsetLeft - (reel.children[0] as HTMLElement).offsetLeft;
  /** Where the page itself is taking a row: what's in the middle on the way there is no choice. */
  const aims = new Map<HTMLElement, number>();
  /** The song's cover to the middle: by the shorter way round when it's next to the one there. */
  function centre(reel: HTMLElement, smooth = false) {
    if (!reel.clientWidth) return;
    const step = stride(reel);
    const to = index() + COPIES;
    const from = Math.round(reel.scrollLeft / step);
    const next = Math.abs(to - from) === 1 || Math.abs(to - from) === songs.length - 1;
    const glides = smooth && !reduced.matches && next && reel.checkVisibility?.({ opacityProperty: true, visibilityProperty: true });
    // (Round the end: from the copy that's next to it.)
    if (glides && Math.abs(to - from) > 1) reel.scrollTo({ left: (to + Math.sign(to - from)) * step, behavior: "instant" });
    if (Math.abs(to * step - reel.scrollLeft) <= 1) return void aims.delete(reel);
    if (glides) aims.set(reel, to);
    else aims.delete(reel);
    reel.scrollTo({ left: to * step, behavior: glides ? "smooth" : "instant" });
  }
  for (const reel of reels) {
    let timer = 0;
    let held = false;
    /** A hand has moved the row since it last came to rest. Only that chooses a song: the focus
     *  scrolls a cover into view too. */
    let swiped = false;
    /** How far apart the covers were when the row was last put right. */
    let step = 0;
    const settle = () => {
      if (reel.clientWidth) step = stride(reel);
      centre(reel);
    };
    const rest = (e?: Event) => {
      clearTimeout(timer);
      if (held || !reel.clientWidth || !phone.matches) return;
      // (A turned screen has covers of another size: the same place is another cover's, not a choice.)
      if (step !== stride(reel)) return settle();
      const at = Math.round(reel.scrollLeft / step);
      if (aims.has(reel)) {
        // (A long frame on the way looks like a rest. The browser says when it's really over.)
        if (!e && Math.abs(aims.get(reel)! * step - reel.scrollLeft) > 8) return;
        swiped = false;
        return centre(reel);
      }
      const cover = reel.children[at] as HTMLElement | undefined;
      // (Still on its way: the next stop will say.)
      if (!cover || Math.abs(at * step - reel.scrollLeft) > 8) return;
      if (!swiped) return;
      swiped = false;
      const { song } = cover.dataset;
      if (song === s.song!.id) centre(reel);
      else if (s.playing) player.play(song!);
      else player.cue(song!, 0);
    };
    const wait = () => {
      clearTimeout(timer);
      timer = window.setTimeout(rest, REST_MS);
    };
    reel.addEventListener("scroll", wait, { passive: true });
    reel.addEventListener("scrollend", rest);
    const hand = () => ((swiped = true), aims.delete(reel));
    reel.addEventListener("wheel", () => (hand(), wait()), { passive: true });
    reel.addEventListener("touchstart", () => (hand(), (held = true)), { passive: true });
    for (const end of ["touchend", "touchcancel"])
      reel.addEventListener(end, () => {
        held = false;
        wait();
      });
    // A tap plays the song, or goes on with the one that's there (data-do would start it over).
    reel.addEventListener("click", (e) => {
      const cover = (e.target as Element).closest<HTMLElement>("[data-song]");
      if (!cover) return;
      e.stopPropagation();
      if (cover.dataset.song === s.song!.id) player.resume();
      else player.play(cover.dataset.song!);
    });
    reel.addEventListener("keydown", (e) => {
      const way = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
      if (!way) return;
      e.preventDefault();
      const next = ([...reel.children].indexOf(e.target as Element) - COPIES + way + songs.length) % songs.length;
      if (s.playing) player.play(songs[next].id);
      else player.cue(songs[next].id, 0);
      (reel.children[next + COPIES] as HTMLElement).focus({ preventScroll: true });
    });
    // The focus gone on, the row is back at the song.
    reel.addEventListener("focusout", (e) => !swiped && !reel.contains(e.relatedTarget as Node | null) && centre(reel, true));
    new ResizeObserver(settle).observe(reel);
  }

  // ---- The sheet: the whole player, from the dock ----
  let opener: HTMLElement | null = null;
  let glide: Animation | undefined;
  let finger: { id: number; y: number; at: number; pulled: number } | null = null;
  const pull = (px: number) => {
    sheet.style.setProperty("--drop", `${px}px`);
    sheet.style.setProperty("--gone", String(Math.min(1, px / sheet.offsetHeight)));
  };
  const closed = () => {
    glide?.cancel();
    sheet.close();
    pull(0);
    opener?.focus({ preventScroll: true });
  };
  function move(closing: boolean, from: number) {
    glide?.cancel();
    sheet.style.setProperty("--gone", closing ? "1" : "0");
    if (reduced.matches) {
      if (closing) closed();
      else pull(0);
      return;
    }
    glide = sheet.animate(
      { transform: [`translateY(${from}px)`, `translateY(${closing ? sheet.offsetHeight + 1 : 0}px)`] },
      closing ? { duration: 245, easing: "cubic-bezier(.36, 0, .79, .43)" } : { duration: 365, easing: "cubic-bezier(.2, .82, .22, 1)" },
    );
    glide.onfinish = closing ? closed : () => pull(0);
  }
  const close = () => move(true, 0);
  /** The peaks and the levels, each frame while the song plays and the sheet shows them. */
  let raf = 0;
  const frame = (now: number) => {
    raf = 0;
    if (!sheet.open) return;
    draw(now);
    if (moving(s) && !reduced.matches) raf = requestAnimationFrame(frame);
  };
  const run = () => (raf ||= requestAnimationFrame(frame));
  for (const b of section.querySelectorAll<HTMLElement>("[data-player]"))
    b.addEventListener("click", () => {
      opener = b;
      sheet.showModal();
      sheet.scrollTop = 0;
      centre(reels[1]);
      move(false, sheet.offsetHeight);
      run();
    });
  get("[data-close]").addEventListener("click", close);
  get("[data-credits]").addEventListener("click", () => credits.showModal());
  // Escape, and the system's own way back.
  sheet.addEventListener("cancel", (e) => {
    e.preventDefault();
    close();
  });
  for (const dialog of [sheet, credits])
    dialog.addEventListener("click", (e) => {
      if (e.target !== dialog || e.clientY >= dialog.getBoundingClientRect().top) return;
      if (dialog === sheet) close();
      else dialog.close();
    });
  // Pulled down by its top or by the song's name. (Sideways is the covers' and the song's place.)
  sheet.addEventListener("pointerdown", (e) => {
    const on = e.target as Element;
    if (!e.isPrimary || e.button || !on.closest(".handle, .readout") || on.closest("button")) return;
    glide?.cancel();
    finger = { id: e.pointerId, y: e.clientY, at: e.timeStamp, pulled: 0 };
    sheet.setPointerCapture(e.pointerId);
  });
  sheet.addEventListener("pointermove", (e) => {
    if (finger?.id !== e.pointerId) return;
    finger.pulled = Math.max(0, e.clientY - finger.y);
    if (!reduced.matches) pull(finger.pulled);
  });
  for (const end of ["pointerup", "pointercancel"] as const)
    sheet.addEventListener(end, (e) => {
      if (finger?.id !== e.pointerId) return;
      const { pulled, at } = finger;
      finger = null;
      const flicked = pulled > FLICK.px && pulled / (e.timeStamp - at) > FLICK.speed;
      move(end === "pointerup" && (flicked || pulled > PULL * sheet.offsetHeight), pulled);
    });

  // The song's place, wherever a finger is on the peaks. (Safari's own slider moves only by its thumb,
  // and there is none to be seen here.)
  const peaks = sheet.querySelector<HTMLInputElement>(".wave input")!;
  for (const type of ["pointerdown", "pointermove"] as const)
    peaks.addEventListener(type, (e) => {
      if (e.pointerType !== "touch" || !e.isPrimary) return;
      const { left, width } = peaks.getBoundingClientRect();
      player.seek(Math.round(Math.max(0, Math.min(1, (e.clientX - left) / width)) * Number(peaks.max)));
    });

  // ---- The lines ----
  let shown = "";
  function lines() {
    const { lyrics, title, artist, lyricsLang } = s.song!;
    const at = lineNow(s);
    if (shown === `${s.song!.id} ${at}`) return;
    shown = `${s.song!.id} ${at}`;
    get(".playing .levels").hidden = !!lyrics.length;
    for (const block of section.querySelectorAll<HTMLElement>(".couplet")) {
      const focused = block.contains(document.activeElement) && document.activeElement!.classList[0];
      const line = (role: string, text: string, ms?: number) => {
        const el = document.createElement(ms === undefined ? "p" : "button");
        el.className = role;
        el.textContent = text;
        if (ms !== undefined) {
          el.dataset.at = String(ms);
          (el as HTMLButtonElement).type = "button";
        }
        return el;
      };
      // Without words of its own the song's name stands there (the sheet has it above).
      const made = lyrics.length ? [] : [line("sung", title), line("next", artist)];
      if (lyrics.length && at < 0) made.push(line("sung", "•••"));
      for (const n of [at, at + 1]) {
        const sung = lyrics[n];
        if (!sung) continue;
        const again = n > at && sung.line === lyrics[at]?.line;
        const el = line(n > at ? "next" : "sung", again ? `↻ ${formatTime(sung.atMs)}` : sung.line, sung.atMs);
        el.classList.toggle("again", again);
        el.ariaLabel = `Play from ${formatTime(sung.atMs)}, ${sung.line}`;
        el.lang = lyricsLang ?? "";
        made.push(el);
      }
      block.hidden = !lyrics.length && sheet.contains(block);
      block.classList.toggle("tall", made.some((el) => el.textContent!.length > LONG));
      block.replaceChildren(...made);
      if (focused) (block.querySelector<HTMLElement>(`button.${focused}`) ?? block.querySelector("button"))?.focus({ preventScroll: true });
    }
  }
  for (const block of section.querySelectorAll<HTMLElement>(".couplet"))
    block.addEventListener("click", (e) => {
      const at = (e.target as Element).closest<HTMLElement>("[data-at]")?.dataset.at;
      if (at === undefined) return;
      player.seek(Number(at));
      player.resume();
    });

  // ---- The header's ground, the browser's own colour, the links to the stops ----
  const solid = () => bar.toggleAttribute("data-solid", phone.matches && stage.getBoundingClientRect().top < -1);
  addEventListener("scroll", solid, { passive: true });
  addEventListener("resize", solid);
  solid();
  const colour = document.querySelector('meta[name="theme-color"]')!;
  const tint = () => {
    const theme = currentTheme();
    colour.setAttribute("content", phone.matches ? getComputedStyle(stage).getPropertyValue(theme === "light" ? "--fl-ground" : "--fd-ground").trim() : GROUND[theme]);
  };
  addEventListener("themechange", () => requestAnimationFrame(tint));
  phone.addEventListener("change", tint);
  // On the plain page the stops are where the page has them.
  for (const a of bar.querySelectorAll<HTMLAnchorElement>("[data-stop-go]"))
    a.addEventListener("click", (e) => {
      const place = stop(a.hash);
      if (!place || live()) return;
      e.preventDefault();
      if (a.hash === "#top") scrollTo({ top: 0, behavior: reduced.matches ? "instant" : "smooth" });
      else place.scrollIntoView({ block: "start", behavior: reduced.matches ? "instant" : "smooth" });
    });
  // Past the phone's width the sheet has no place.
  phone.addEventListener("change", () => {
    if (phone.matches) return;
    for (const dialog of [credits, sheet]) dialog.close();
    pull(0);
  });

  let song = s.song;
  player.subscribe(() => {
    if (!s.song || !phone.matches) return;
    lines();
    if (sheet.open) run();
    if (song === s.song) return;
    song = s.song;
    for (const reel of reels) centre(reel, true);
    tint();
  });
  tint();
  lines();
  // (The files behind their row again, where they were listed without this script.)
  delete root.dataset.phoneLess;
}

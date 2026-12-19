import { clipBottom } from "./selection";
import { HOLDS, LEN, approach, easeMove, seg } from "./story-math";

const mix = (a: number, b: number, p: number) => a + (b - a) * p;
const ease = (p: number, a: number, b: number) => {
  const x = seg(p, a, b);
  return x * x * (3 - 2 * x);
};
const px = (n: number) => n.toFixed(2) + "px";

// Layout coordinates stay stable during the header and window animations.
function offset(child: HTMLElement, parent: HTMLElement) {
  let x = 0, y = 0;
  for (let el: HTMLElement | null = child; el && el !== parent; el = el.offsetParent as HTMLElement | null) {
    x += el.offsetLeft;
    y += el.offsetTop;
  }
  return { x, y };
}

// An invisible player must also get out of the way of clicks and Tab.
function fade(el: HTMLElement, amount: number) {
  el.style.opacity = String(amount);
  el.style.visibility = amount > 0 ? "" : "hidden";
}

/** The deck folds from right to left, then the live window opens out of it.
 *  Both ends belong to the normal page. No scroll capture or extra track. */
export function bindHandoff(opening: HTMLElement) {
  const stage = document.querySelector<HTMLElement>("[data-stage]")!;
  const first = stage.querySelector<HTMLElement>("[data-first]")!;
  const slot = stage.querySelector<HTMLElement>("[data-win-slot]")!;
  const body = slot.querySelector<HTMLElement>("[data-win-body]")!;
  const bar = body.querySelector<HTMLElement>(".bar")!;
  const play = bar.querySelector<HTMLElement>(".play")!;
  const panes = body.querySelectorAll<HTMLElement>(".main, .sidebar");
  const queue = body.querySelector<HTMLElement>(".queue")!;
  const deck = opening.querySelector<HTMLElement>(".deck")!;
  const transport = deck.querySelector<HTMLElement>(".transport")!;
  const actions = [...transport.querySelectorAll<HTMLButtonElement>("[data-do]")].map(button => ({
    button,
    peer: bar.querySelector<HTMLButtonElement>(`[data-act="${button.dataset.do}"]`)!,
  }));
  // A fast scroll or a resize can skip the frame where the controls meet.
  // Follow the focused button even if the previous layout was already cleared.
  function followFocus(focus: Element | null, joined: boolean) {
    for (const { button, peer } of actions) {
      if (focus === (joined ? button : peer)) (joined ? peer : button).focus({ preventScroll: true });
    }
  }
  const cover = deck.querySelector<HTMLElement>(".cover-switch")!;
  const header = document.querySelector<HTMLElement>("[data-site-bar]")!;
  const thumb = header.querySelector<HTMLElement>(".np-thumb")!;
  const songButton = thumb.parentElement!;
  const phone = matchMedia("(width < 761px)");
  const credit = opening.querySelector<HTMLElement>(".record-foot")!;
  const reduced = matchMedia("(prefers-reduced-motion: reduce)");
  let render: ((y: number, settled?: number) => void) | undefined;
  // In stacked layouts a pause completes the tuck or the cover's trip
  // to the header. Resume from that shape without moving the page.
  let anchor: { at: number; shown: number; lo: number; hi: number } | undefined;
  let idle = 0;
  let settling = 0;
  let touching = false;
  let pressed = false;
  // Follow a flick at a readable speed. Each frame heads for the latest
  // scroll position, including when the visitor changes direction.
  let cursor: number | undefined;
  let shape = .09;
  let destination = .09;
  let last = 0;
  let catchingUp = false;
  function pace(target: number) {
    const now = performance.now();
    const dt = Math.min(32, now - last);
    // Keep vertical travel tied to the page, but commit to a shape before
    // animating its width. Otherwise one notch can start opening the window
    // and the idle timer will pull it straight back. Leave a little room
    // to reverse at each boundary without toggling between shapes.
    const foldAt = cursor != null && destination >= .38 ? .19 : .23;
    const joinAt = cursor != null && destination === .76 ? .61 : .65;
    const compact = Math.max(.38, Math.min(.49, target));
    destination = target < foldAt ? .09 : target >= joinAt ? .76 : compact;
    shape = cursor == null ? destination : approach(shape, destination, dt / 800);
    cursor = approach(cursor ?? target, target, dt / 630);
    last = now;
    catchingUp = cursor !== target || shape !== destination;
    if (catchingUp) settling = requestAnimationFrame(update);
    return cursor;
  }

  function cancel() {
    clearTimeout(idle);
    cancelAnimationFrame(settling);
  }
  function pose(raw: number, lo: number, hi: number, split: number) {
    if (raw <= lo || raw >= hi) {
      anchor = undefined;
      return raw;
    }
    const a = anchor;
    let shown = raw;
    if (a && a.lo === lo && a.hi === hi) {
      // A tiny reversal around the midpoint shouldn't undo a finished fold.
      split += .09 * (lo + hi - 2 * a.shown);
      shown = raw < a.at
        ? mix(lo, a.shown, seg(raw, lo, a.at))
        : mix(a.shown, hi, seg(raw, a.at, hi));
    }
    const end = raw < split ? lo : hi;
    if (catchingUp || touching || pressed || end === shown) return shown;
    const y = scrollY;
    const settle = () => {
      const duration = mix(200, 420, Math.abs(end - shown) / (hi - lo));
      const start = performance.now();
      const tick = (now: number) => {
        if (scrollY !== y || touching || reduced.matches) return;
        const t = seg(now - start, 0, duration);
        anchor = { at: raw, shown: t === 1 ? end : mix(shown, end, easeMove(t)), lo, hi };
        render?.(y, anchor.shown);
        if (!document.getSelection()?.isCollapsed) dispatchEvent(new Event("placechange"));
        if (t < 1) settling = requestAnimationFrame(tick);
      };
      settling = requestAnimationFrame(tick);
    };
    idle = window.setTimeout(() => {
      // Give someone aiming at a control time to press it.
      if (deck.querySelector(":is(button, input, a):hover")) idle = window.setTimeout(settle, 300);
      else settle();
    }, 180);
    return shown;
  }

  let active = false;
  function clear() {
    if (!active) return;
    active = false;
    opening.removeAttribute("data-carry");
    opening.removeAttribute("data-gather");
    header.removeAttribute("data-receive");
    cover.style.removeProperty("transform");
    songButton.style.removeProperty("--arrival");
    stage.removeAttribute("data-unfold");
    first.style.removeProperty("translate");
    for (const prop of ["transform", "--skin", "--fold", "--buttons", "--skin-alpha", "--play-size", "--trim", "--shift"]) deck.style.removeProperty(prop);
    for (const el of [deck, credit, body, bar]) {
      el.style.removeProperty("opacity");
      el.style.removeProperty("visibility");
    }
    for (const pane of panes) clipBottom(pane, null);
    clipBottom(queue, null);
    body.style.removeProperty("clip-path");
    bar.style.removeProperty("translate");
  }

  // Read only on layout, with both players in their normal positions.
  function measure() {
    cancel();
    clear();
    render = undefined;
    if (reduced.matches || !first.hasAttribute("data-shown")) {
      cursor = undefined;
      catchingUp = false;
      anchor = undefined;
      return;
    }
    const end = Math.round(stage.getBoundingClientRect().top + scrollY);
    const from = deck.getBoundingClientRect();
    const start = from.top + scrollY;
    const art = cover.getBoundingClientRect();
    const size = thumb.offsetWidth;
    // The active section normally expands to show its name. Measure the
    // receiving header with that label tucked away, even after a resize.
    if (phone.matches && size && end - scrollY > 1) {
      header.toggleAttribute("data-receive", true);
      active = true;
    }
    const { x: tx, y: ty } = offset(thumb, header);
    const buttons = transport.getBoundingClientRect();
    const to = slot.getBoundingClientRect();
    const scale = to.width / body.offsetWidth;
    const wide = first.dataset.laid === "wide" && to.width > 370;
    const h = Math.min(end, innerHeight);
    const top = to.top - first.getBoundingClientRect().top;
    const x = to.left + bar.offsetLeft * scale;
    const y = top + bar.offsetTop * scale;
    const width = bar.offsetWidth * scale;
    const height = bar.offsetHeight * scale;
    const clearance = bar.offsetHeight + 2 * bar.offsetLeft;
    const small = Math.min(1, 76 / from.height);
    const pocket = Math.min(394, width - 8);
    const buttonX = buttons.left - from.left;
    const playAt = offset(play, bar);
    const playX = (playAt.x + play.offsetWidth / 2) * scale;
    const playY = (playAt.y + play.offsetHeight / 2) * scale;
    const playSize = play.offsetWidth * scale / transport.querySelector<HTMLElement>(".pp")!.offsetWidth;

    const slack = Math.max(0, Math.min(h * .15, innerHeight - y - height - 32));
    render = (scroll, settled) => {
      const remaining = Math.max(0, end - scroll);
      const progress = 1 - remaining / h;
      // Only reveal the full deck for controls that disappear in the fold.
      // The transport remains usable at either size.
      const focus = document.activeElement;
      const keepDeck = deck.contains(focus) && (!wide || !transport.contains(focus)) && focus?.matches(":focus-visible");
      // A flick may land just beyond the app heading. Finish the fold while
      // the stage is pinned, but skip it on jumps past the first hold.
      const past = remaining <= 1 && (!wide || cursor == null || scroll > end + HOLDS[0] * LEN || !document.documentElement.hasAttribute("data-story"));
      // On short laptops the opening can exceed one viewport. Keep the
      // wide deck at its starting point so the first flick still folds it.
      if (past || (progress < 0 && !wide && !phone.matches) || stage.hasAttribute("data-win-away") || keepDeck) {
        cursor = undefined;
        catchingUp = false;
        anchor = undefined;
        const toApp = remaining <= 1 && wide && active && transport.contains(focus);
        clear();
        if (toApp) followFocus(focus, true);
        return;
      }
      const distance = start - scroll;
      if (phone.matches && size) {
        // On a phone the cover leaves the controls and slips into the song
        // button. Let the following row of records scroll by underneath.
        active = true;
        const top = art.top - from.top + distance;
        const span = Math.min(196, h * .35) + art.top - from.top - ty;
        const raw = 1 - seg(top - ty, 0, span);
        const shown = settled ?? pose(raw, 0, 1, .48);
        const t = ease(shown, 0, 1);
        const rise = Math.max(0, shown - raw) * span;
        const travel = ease(t, .21, .94);
        const scale = mix(1, size / art.width, travel);
        const arrival = 1 - ease(top - rise, ty + 4, ty + size);
        const state = t < .35 ? "leaving" : "cover";
        header.toggleAttribute("data-receive", true);
        songButton.style.setProperty("--arrival", String(arrival));
        if (opening.dataset.gather !== state) opening.dataset.gather = state;
        deck.style.setProperty("--fold", String(1 - ease(t, 0, .35)));
        cover.style.transform = `translate(${px((tx - art.left) * travel)}, ${px(-rise)}) scale(${scale})`;
        fade(deck, 1 - arrival);
        return;
      }
      if (!wide) {
        // With the window below the text, tuck the deck under the header.
        const tuck = ease(settled ?? pose(seg(distance, 52, Math.min(260, h * .42)), 0, 1, .5), 0, 1);
        if (tuck === 1 || distance < -from.height) return clear();
        active = true;
        deck.style.transform = "scale(" + mix(.74, 1, tuck) + ")";
        fade(deck, tuck);
        return;
      }
      const travelAt = pace(Math.max(.09, Math.min(.76, progress)));
      if (!catchingUp && remaining <= 1) {
        clear();
        followFocus(focus, true);
        return;
      }
      const p = shape;
      if (p <= .09) return clear();
      active = true;
      const state = p < .2 ? "fold" : p < .76 ? "compact" : "joined";
      const joined = state === "joined";
      if (opening.dataset.carry !== state) opening.dataset.carry = state;
      const fold = ease(p, .09, .38);
      const over = ease(travelAt, .16, .6) * fold;
      // Align the controls a full frame (at most 32 / 800) before the swap.
      const join = ease(p, .49, .72);
      const s = mix(mix(1, small, fold), height / from.height, join);
      const w = mix(mix(from.width, pocket, fold), width, join);
      const left = mix(mix(from.left, x + width - pocket, fold), x, join);
      // Borrow the room below the window while it opens. The controls
      // meet above the viewport edge with room to read the song title.
      const drop = Math.min(slack, remaining) * join;
      const offset = catchingUp ? Math.max(0, progress - travelAt) * h : 0;
      // Keep the incoming headline below the player until it fits beside it.
      first.style.translate = offset && travelAt < .46 ? "0 " + px(offset * (1 - ease(travelAt, .23, .46))) : "";
      const cy = mix(start - end + remaining + offset + from.height / 2, y + drop + height / 2, over);
      const controls = mix(buttonX, pocket / small - buttons.width - 14, fold);
      const dx = mix(controls, playX / s - buttons.width / 2, join) - buttonX;
      const dy = (playY - height / 2) * join / s;
      deck.style.transform = `translate(${px(left - from.left)}, ${px(cy - distance - from.height / 2)}) scale(${s.toFixed(5)})`;
      deck.style.setProperty("--skin", px(w / s));
      deck.style.setProperty("--trim", px(from.width - w / s));
      deck.style.setProperty("--shift", px(dx));
      deck.style.setProperty("--buttons", px(dx) + " " + px(dy));
      deck.style.setProperty("--play-size", String(mix(1, playSize / s, join)));
      deck.style.setProperty("--fold", String(1 - ease(p, .09, .2)));
      // Crossfade the surfaces, switch the aligned controls in a single frame.
      deck.style.setProperty("--skin-alpha", String(1 - ease(p, .69, .76)));
      fade(deck, joined ? 0 : 1);
      fade(credit, 1 - ease(Math.max(p, progress), .22, .34));

      // The window rises with the page. Keep its controls on the deck's baseline
      // until the window's own bottom catches up, in the replica's local pixels.
      stage.toggleAttribute("data-unfold", progress < .8 || !joined);
      const lift = (remaining - drop) / scale;
      bar.style.translate = "0 " + px(-lift);
      fade(bar, ease(p, .67, .74));
      // The queue already ends above the controls. The other panes fill
      // the window, including the cover and its title beside the lyrics.
      for (const pane of panes) clipBottom(pane, lift + clearance);
      clipBottom(queue, lift);
      // Reveal the window from behind the expanding deck. Before its top
      // reaches the deck, even the shadow should stay out of sight.
      const room = y + drop - (remaining + top);
      fade(body, ease(room, 0, 68) * ease(p, .61, .74));
      body.style.clipPath = `inset(-96px -96px ${px(lift - 96 * ease(progress, .91, 1))} -96px round 12px)`;
      followFocus(focus, joined);
    };
    render(scrollY);
  }
  let frame = 0;
  const layout = () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(measure);
  };
  const update = () => {
    cancel();
    render?.(scrollY);
    if (active && !document.getSelection()?.isCollapsed) dispatchEvent(new Event("placechange"));
  };
  // Don't pull a button or the scrubber out from under a held pointer.
  deck.addEventListener("pointerdown", () => {
    pressed = true;
    cancel();
  });
  const release = () => {
    if (!pressed) return;
    pressed = false;
    update();
  };
  for (const type of ["pointerup", "pointercancel", "blur"]) addEventListener(type, release);
  const touch = (e: TouchEvent) => {
    touching = e.touches.length > 0;
    if (touching) cancel();
    else update();
  };
  for (const type of ["touchstart", "touchend", "touchcancel"] as const) {
    addEventListener(type, touch, { passive: true });
  }
  // ResizeObserver runs after layout, before paint. Waiting another frame
  // would leave the cover aimed at the previous header or window position.
  const resize = new ResizeObserver(() => {
    cancelAnimationFrame(frame);
    measure();
  });
  for (const item of [opening, slot, deck, thumb, header.querySelector("[data-row]")!]) resize.observe(item);
  new MutationObserver(layout).observe(first, { attributes: true, attributeFilter: ["data-laid", "data-shown"] });
  new MutationObserver(layout).observe(stage, { attributes: true, attributeFilter: ["data-win-away"] });
  header.addEventListener("barstate", layout);
  reduced.addEventListener("change", layout);
  addEventListener("resize", () => { cursor = undefined; catchingUp = false; layout(); });
  addEventListener("scroll", update, { passive: true });
  deck.addEventListener("focusin", (e) => {
    if (!transport.contains(e.target as Node)) update();
  });
}

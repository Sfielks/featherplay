// The app driven from outside its window: on a phone the page's dock is the window's player bar,
// and four choices under it show the app's player, its queue, its lyrics and its place in the tray.
//
// What changes in the window is a property of the replica, not of its looks: the store says who has
// the transport, each replica says so on its root (data-transport), and replica.css leaves out the
// player bar and the room it took. The page never reaches into the app's own parts. site/README.md
// has the whole contract.
import type { Player, PlayerState } from "../../demo/player";

export type Step = "narrow" | "queue" | "lyrics" | "tray";

/** Shows one of the four, in one step: nothing in between (a page without its queue) is drawn
 *  or said. */
export function showStep(player: Player, step: Step): void {
  if (step === "tray") return player.minimise();
  player.together(() => {
    // (Asked for by name, the lyrics come even where their setting is off.)
    if (step === "lyrics" && !player.state.lyricsOn) player.setLyrics(true);
    if (step === "queue") player.setQueueTab("next");
    player.show(step === "queue" ? "home" : step === "lyrics" ? "lyrics" : "now");
    player.toggleQueue(step === "queue");
    player.restore();
  });
}

/** Which of the four the app shows. */
export const stepOf = (s: Pick<PlayerState, "minimised" | "view" | "queueOpen">): Step =>
  s.minimised ? "tray" : s.view === "lyrics" ? "lyrics" : s.view !== "now" && s.queueOpen ? "queue" : "narrow";

/** The app is driven from outside while `query` matches, its windows ([data-outside]) only to be
 *  looked at. Then everything in it is as it was. */
export function bindOutside(player: Player, query: MediaQueryList): void {
  let before: Pick<PlayerState, "view" | "queueOpen" | "queueTab" | "sideOpen" | "minimised"> | null = null;
  const set = () => {
    if (query.matches === !!before) return;
    for (const el of document.querySelectorAll<HTMLElement>("[data-outside]")) el.inert = query.matches;
    if (query.matches) {
      const { view, queueOpen, queueTab, sideOpen, minimised } = player.state;
      before = { view, queueOpen, queueTab, sideOpen, minimised };
      player.together(() => {
        player.toggleSide(false);
        if (!minimised) showStep(player, "narrow");
      });
      return;
    }
    const { view, queueOpen, queueTab, sideOpen, minimised } = before!;
    before = null;
    player.together(() => {
      player.show(view);
      player.toggleQueue(queueOpen);
      player.setQueueTab(queueTab);
      player.toggleSide(sideOpen);
      if (minimised) player.minimise();
      else player.restore();
    });
  };
  set();
  query.addEventListener("change", set);
}

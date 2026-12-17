// The join page (src/pages/join.astro): reads the room code from the address
// (`/join/ABCD-2345`; `/join#ABCD-2345` too), shows it, points "Open in featherplay" at
// featherplay://join/<code> and lets the code be copied. Nothing is sent anywhere: the page
// never calls the relay.
import { appLink, parseRoomCode } from "../data/room";

const root = document.querySelector<HTMLElement>("[data-join]");
if (root) {
  const code = parseRoomCode(location.pathname) ?? parseRoomCode(decodeURIComponent(location.hash.slice(1)));
  root.dataset.state = code ? "code" : "none";
  if (code) {
    for (const el of root.querySelectorAll("[data-join-code]")) el.textContent = code;
    for (const a of root.querySelectorAll<HTMLAnchorElement>("[data-join-open]")) {
      a.href = appLink(code);
      a.hidden = false;
    }
    const copy = root.querySelector<HTMLButtonElement>("[data-join-copy]");
    const said = root.querySelector<HTMLElement>("[data-join-copied]");
    if (copy && navigator.clipboard) {
      copy.hidden = false;
      copy.addEventListener("click", () => {
        navigator.clipboard.writeText(code).then(
          () => {
            if (said) said.textContent = "Code copied";
            copy.dataset.done = "true";
          },
          () => undefined,
        );
      });
    }
  }
}

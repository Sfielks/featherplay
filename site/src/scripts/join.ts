// The join page (src/pages/join.astro): reads the room code from the address
// (`/join/ABCD-2345`; `/join#ABCD-2345` too), shows it, points "Open in featherplay" at
// featherplay://join/<code> and lets the code be copied. Nothing is sent anywhere: the page
// never calls the relay.
import { appLink, hashRoomCode, parseRoomCode } from "../data/room";

const root = document.querySelector<HTMLElement>("[data-join]");
if (root) {
  const pathCode = parseRoomCode(location.pathname);
  const label = root.querySelector<HTMLElement>("[data-join-code]")!;
  const empty = label.textContent;
  const open = root.querySelector<HTMLAnchorElement>("[data-join-open]")!;
  const copy = root.querySelector<HTMLButtonElement>("[data-join-copy]")!;
  const status = root.querySelector<HTMLElement>("[data-join-copied]")!;
  const send = root.querySelector<HTMLButtonElement>("[data-join-send]")!;
  const sent = root.querySelector<HTMLElement>("[data-join-sent]")!;
  const where = sent.textContent;
  // The system's own sheet where there is one, else copied.
  if (navigator.share) send.textContent = "Share invite link";
  let code: string | null = null;

  // A second invitation or a history step can change only the fragment.
  const sync = () => {
    code = pathCode ?? hashRoomCode(location.hash);
    root.dataset.state = code ? "code" : "none";
    label.textContent = code ?? empty;
    status.textContent = "";
    if (code) open.href = appLink(code);
    else open.removeAttribute("href");
    open.hidden = !code;
    copy.hidden = !code || !navigator.clipboard;
    send.hidden = !code;
    sent.textContent = where;
  };
  sync();
  if (!pathCode) {
    addEventListener("hashchange", sync);
    // Keep a fragment invitation in the address when skipping to the content or back to the top.
    for (const link of document.querySelectorAll<HTMLAnchorElement>('a[href="#main"], a[href="#top"]')) {
      link.addEventListener("click", (event) => {
        if (!code || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
        event.preventDefault();
        const top = link.hash === "#top";
        const target = top ? document.querySelector<HTMLElement>("[data-site-bar] a") : root;
        target?.focus({ preventScroll: true });
        if (top) window.scrollTo(0, 0);
        else root.scrollIntoView();
      });
    }
  }

  send.addEventListener("click", async () => {
    if (navigator.share) {
      try {
        return await navigator.share({ title: document.title, url: location.href });
      } catch (e) {
        if ((e as Error).name === "AbortError") return;
      }
    }
    try {
      await navigator.clipboard.writeText(location.href);
      sent.textContent = "Link copied. Open it on Windows or Linux.";
    } catch {
      sent.textContent = "Copy this page’s address and open it on Windows or Linux.";
    }
  });

  copy.addEventListener("click", async () => {
    const current = code;
    if (!current) return;
    try {
      await navigator.clipboard.writeText(current);
      if (code === current) status.textContent = "Code copied";
    } catch {
      if (code === current) status.textContent = "Select the code to copy it manually.";
    }
  });
}

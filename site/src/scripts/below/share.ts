// The link for the computer featherplay runs on: from the opening, the download and the footer
// ([data-send]). The system's own sheet where there is one, else copied, else the link itself to
// take. The words say which before the page paints (boot.js: data-share).
import { closeSheet, openSheet } from "./sheet";

export function bindShare(): void {
  const url = document.querySelector<HTMLLinkElement>('link[rel="canonical"]')!.href + "#download";
  for (const send of document.querySelectorAll<HTMLButtonElement>("[data-send]")) {
    const label = send.querySelector("[data-send-label]")!;
    const status = send.nextElementSibling!;
    const words = [...label.childNodes];
    let reset = 0;
    // (In place of desk.ts's, on a tablet turned upright.)
    send.onclick = async () => {
      if (navigator.share) {
        try {
          return await navigator.share({ title: "featherplay", url });
        } catch (e) {
          if ((e as Error).name === "AbortError") return;
        }
      }
      try {
        await navigator.clipboard.writeText(url);
      } catch {
        return show(send);
      }
      // (As wide as it was, so nothing beside it moves.)
      send.style.minWidth = `${send.getBoundingClientRect().width}px`;
      label.textContent = status.textContent = "Link copied";
      clearTimeout(reset);
      reset = window.setTimeout(() => {
        label.replaceChildren(...words);
        status.textContent = send.style.minWidth = "";
      }, 2400);
    };
  }

  function show(from: HTMLElement) {
    const say = document.createElement("p");
    say.textContent = "Open this link on Windows or Linux.";
    const field = document.createElement("input");
    field.type = "text";
    field.readOnly = true;
    field.value = url;
    field.ariaLabel = "Desktop link";
    field.addEventListener("keydown", (e) => {
      if (e.key !== "Enter") return;
      // (Or the same press goes to the button the focus returns to.)
      e.preventDefault();
      closeSheet();
    });
    openSheet(from, "Copy desktop link", say, field);
    field.focus();
    field.select();
  }
}

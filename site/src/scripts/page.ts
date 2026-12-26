// Common page boot shared by every page (Base.astro): theme, selection, anchors, footer
// underlines, the headings that open and close the words under them (the footer's and, on a phone,
// the home page's), and releasing split sections.
import { initTheme } from "./theme";
import { bindSelection } from "./selection";
import { bindAnchors } from "./anchors";
import { bindUnderlines } from "./underline";
import { bindFolds } from "./fold";
import { releaseSections } from "./release";

export function startPage(): void {
  initTheme();
  bindSelection();
  bindAnchors();
  bindUnderlines();
  bindFolds();
  releaseSections();
}

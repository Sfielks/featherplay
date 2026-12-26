// The stills only the markup names (Journey.astro). Apart from the others, so that no script carries
// their names.
import { markup } from "./manifest.json";
import { named } from "./stills";

/** By theme: the first paint's small ones of the opening (`poster`; `phone` for an upright screen;
 *  `hand` for a phone, wide enough for every crop phone.css makes of it), and the page's without
 *  script (`small-tray` and so on). */
export const inMarkup = { dark: named(markup.dark), light: named(markup.light) };

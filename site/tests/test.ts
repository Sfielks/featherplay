import { test as base } from "@playwright/test";
import { withoutScene } from "./helpers";

export { expect, type Page } from "@playwright/test";

/** `test` for the specs that aren't about the opening's 3D scene but time what moves on the home
 *  page beside others doing the same: the scene never comes there, so its stage goes on with its
 *  stills (src/scripts/journey.ts). Without a GPU a scene takes every core there is while it
 *  moves, from the tests beside it too. The scene, and the page with it, are for the specs that take
 *  Playwright's own `test`: journey, scene, csp, privacy and everything in the timing project. */
export const test = base.extend<{ stills: void }>({
  stills: [
    async ({ page }, use) => {
      await withoutScene(page);
      await use();
    },
    { auto: true },
  ],
});

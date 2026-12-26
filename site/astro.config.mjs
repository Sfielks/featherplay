import { createRequire } from "node:module";
import { pathToFileURL } from "node:url";
import { defineConfig } from "astro/config";

// (Vite is Astro's own dependency, not the site's.)
const { minify } = await import(pathToFileURL(createRequire(createRequire(import.meta.url).resolve("astro/package.json")).resolve("vite")));

// The opening's 3D scene (src/scene/) on its own: the dev server gets a page that shows it alone, at
// /scene. No build has that page.
const scene = {
  name: "scene",
  hooks: {
    "astro:config:setup": ({ command, injectRoute }) => {
      if (command === "dev") injectRoute({ pattern: "/scene", entrypoint: "./src/scene/view/view.astro" });
    },
  },
};

/** Vite wraps every `import()` in a helper that first loads the styles the imported script brings (2 KB in
 *  the home page's script). The scripts loaded this way, the scene, a desktop's and a phone's, bring none:
 *  here the helper only imports, and a build where one does bring some stops. */
const plainImports = {
  name: "plain-imports",
  enforce: "pre",
  apply: "build",
  applyToEnvironment: (environment) => environment.name === "client",
  load: {
    filter: { id: /^\0vite\/preload-helper/ },
    handler: () => "export const __vitePreload = (load) => load();",
  },
  generateBundle(_, bundle) {
    for (const file of Object.values(bundle))
      if (file.type === "chunk" && file.isDynamicEntry && file.viteMetadata?.importedCss.size) this.error(`${file.fileName} brings styles, which a plain import() doesn't load`);
  },
};

/** The script before the first paint (boot.js) is a file taken as it is: here it's minified like the
 *  others. */
const smallBoot = {
  name: "small-boot",
  apply: "build",
  async generateBundle(_, bundle) {
    for (const file of Object.values(bundle)) {
      if (file.type !== "asset" || !/(?:^|\/)boot\.[\w-]+\.js$/.test(file.fileName)) continue;
      const { code, errors } = await minify("boot.js", String(file.source));
      if (errors.length) this.error(errors[0].message);
      file.source = code;
    }
  },
};

/** The home page's own script in one file (src/scripts/home.ts): the demo, its player and the opening.
 *  What the other pages load too, the bar and what it needs, stays apart, in `page`, so they don't
 *  fetch the demo. What only a desktop needs (src/scripts/desk.ts) and what only a phone does
 *  (src/scripts/phone.ts) are loaded with an import(), a file each named after its entry: neither
 *  visitor downloads the other's, and scripts/budget.mjs tells them apart by these names. */
const groups = [
  { name: "page", test: /[\\/]src[\\/]scripts[\\/](?:anchors|bar|clock|moves|page|release|selection|settled|theme|underline)\./, priority: 1 },
  { name: "player", test: /[\\/]src[\\/](?:demo[\\/](?!window-drag)|scripts[\\/](?:faq|first(?:-math)?\.|fit|home|journey|leaves-out|light|notes|numbers|segmented))/ },
];

// Static output only: the site is a few files on Cloudflare's static assets.
//
// Every script and stylesheet is a file under /_astro/, never inlined into a page, so the
// Content-Security-Policy in public/_headers allows scripts and style sheets from 'self' alone
// (no hashes to keep in step). tests/csp.spec.ts fails if a page grows an inline one.
export default defineConfig({
  site: "https://featherplay.candygoogy.dev",
  output: "static",
  trailingSlash: "ignore",
  scopedStyleStrategy: "class",
  build: { inlineStylesheets: "never", format: "file" },
  integrations: [scene],
  vite: {
    plugins: [plainImports, smallBoot],
    build: {
      // Keep native nesting and the prefixes Safari 17 needs, including -webkit-backdrop-filter.
      cssTarget: "safari17.2",
      // Scripts and styles are never inlined (the CSP); other assets keep Vite's default.
      assetsInlineLimit: (file) => (/\.(?:m?js|css)$/.test(file) ? false : undefined),
    },
    environments: { client: { build: { rolldownOptions: { output: { codeSplitting: { groups } } } } } },
  },
  devToolbar: { enabled: false },
  compressHTML: true,
});

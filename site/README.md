# The featherplay website

Astro, built with pnpm. The commands are in the repository's `CONTRIBUTING.md` ("The website"),
plus `pnpm sets` below.

## The demo's songs

The players on the page show six songs, each on a cover of its own, without sound. They come
from a **song set**: a folder under `src/sets/` holding everything that names the songs.

- `src/sets/<set>/songs.ts`: the songs (titles, artists, releases, lengths, synced lyrics and
  their romanization, colours, the short credit beside the players), where the demo starts,
  the made-up playlists, the window's description for screen readers and the `/credits` page's
  wording. The shape is `src/data/song-types.ts`.
- `src/sets/<set>/fields.css`: Now playing's colours for each cover, written by
  `node scripts/fields.mjs` (add `SONG_SET=<set>` for a set that isn't the one built). Run it
  when a cover changes, then commit it.
- `public/covers/`: every set's covers (480 px AVIF, 25 KB at most). A build keeps only its own
  set's covers (`astro.config.mjs`).

Two sets exist: `cpk`, songs from the film *Cosmic Princess Kaguya!* and around it (the
default), and `free`, six tracks their artists share under Creative Commons licences, with the
site's own drawn covers and their credits in the artists' wording.

## Swapping the songs

One line chooses the set, in `src/data/song-set.ts`:

```ts
export const SONG_SET: "cpk" | "free" = "free";
```

Then check and build:

```
pnpm sets      # builds every set on its own: budget, and no other set's names in it
pnpm unit
pnpm build && pnpm budget
```

`pnpm sets` builds into `node_modules/.song-sets/<set>/` and fails if a build of one set holds
any song, artist, release, playlist or cover name of another (for the film's set also 超かぐや姫,
Kaguya, CPK, ryo, supercell, BUMP, やなぎなぎ and Miku). The Playwright specs are written for the
default set's songs, so after a swap some of them name songs that are gone; the site itself is
checked by `pnpm sets`.

Deploy as usual (with the owner's yes): `pnpm build`, then `pnpm exec wrangler deploy`. A build
can also pick a set for one run without the edit: `SONG_SET=free pnpm build`.

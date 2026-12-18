# The featherplay website

Astro, built with pnpm. The commands are in the repository's `CONTRIBUTING.md` ("The website"),
plus `pnpm sets` below.

## The demo's songs

The players on the page show six songs, each on a cover of its own, and play short clips of
them where the set has sound. They come from a **song set**: a folder under `src/sets/` holding
everything that names the songs.

- `src/sets/<set>/songs.ts`: the songs (titles, artists, releases, lengths, synced lyrics and
  their romanization, colours, the short credit beside the players, the clips if any), where
  the demo starts, the made-up playlists, the window's description for screen readers and the
  `/credits` page's wording. The shape is `src/data/song-types.ts`.
- `src/sets/<set>/fields.css`: Now playing's colours for each cover, written by
  `node scripts/fields.mjs` (add `SONG_SET=<set>` for a set that isn't the one built). Run it
  when a cover changes, then commit it.
- `public/covers/`: every set's covers (480 px AVIF, 25 KB at most). A build keeps only its own
  set's covers (`astro.config.mjs`).
- `public/music/`: the clips, each song's in two encodings (Opus in WebM, AAC in M4A for
  Safari), about 0.7 MB each. A build keeps only its own set's clips, and a set without clips
  ships no `music/` folder.

Two sets exist: `free` (the default), six tracks their artists share under Creative Commons
licences (CC BY), with short clips of their sound, the site's own drawn covers and their credits
in the artists' wording; and `cpk`, songs from the film *Cosmic Princess Kaguya!* and around it,
silent, kept in the repository but not shipped.

### The sound

A song with a `clip` plays it (`src/demo/audio.ts`): nothing loads until the visitor presses
play, and then only the playing song's clip (`media-src 'self'` in `public/_headers`). The
player's clock keeps to the clip (`followSound` in `src/demo/player.ts`): it waits while the clip
loads, ends the song where the clip ends, and is set back to it when the two drift apart, so the
lyric lines follow what's heard. A hidden tab stops the clock and the sound together. The Sound
switch on the credit line mutes it; if the browser refuses to start the sound, the demo goes on
muted and the switch shows it. A set without clips has no switch and no audio element, and its
first-screen button reads "Try the player" instead of "Play a song".

The clips are short excerpts, trimmed from the artists' releases, faded in and out, levelled and
transcoded for the web; the credits page says so, as CC BY asks of a changed work. The lyric
timings are relative to each clip's start.

## Swapping the songs

One line chooses the set, in `src/data/song-set.ts`:

```ts
export const SONG_SET: "cpk" | "free" = "free";
```

`tsconfig.json`'s `@song-set` path names the same set, for editors and the Playwright specs:
change it with the word.

Then check and build:

```
pnpm sets      # builds every set on its own: budget, and no other set's names in it
pnpm unit
pnpm build && pnpm budget
```

`pnpm sets` builds into `node_modules/.song-sets/<set>/` and fails if a build of one set holds
any song, artist, release, playlist or cover name of another (for the film's set also 超かぐや姫,
Kaguya, CPK, ryo, supercell, BUMP, やなぎなぎ and Miku), or if a set without clips ships any
sound (a `music/` folder, a Sound switch, a clip path). The Playwright specs read the songs of the
set `tsconfig.json` names, but some still name the film's songs, covers or colours outright, so
on the free set those fail; the site itself is checked by `pnpm sets`.

Deploy as usual (with the owner's yes): `pnpm build`, then `pnpm exec wrangler deploy`. A build
can also pick a set for one run without the edit: `SONG_SET=free pnpm build`.

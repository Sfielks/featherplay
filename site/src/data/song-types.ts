// The shape of a song set (src/sets/<name>/songs.ts): the demo's songs and every piece of text
// on the site that names them. src/data/song-set.ts picks the set the site is built with.

export type LyricLine = {
  atMs: number;
  line: string;
  /** The line's romanization, shown under it (the app's romanization option). */
  ro?: string;
};

/** A run of text: plain, a link, or a work's name (set in italics). */
export type Rich = (string | { text: string; href?: string; work?: boolean })[];

export type Song = {
  id: string;
  title: string;
  artist: string;
  /**
   * The release it's from, as Now playing's third line shows it ("album · year"). None for a
   * track that isn't on one: the app leaves the line out for a track without an album.
   */
  album?: { title: string; year: string; single?: boolean };
  /** Under public/covers/, the release's artwork (or the set's own drawing). One song a cover. */
  cover: string;
  /**
   * The cover's colour, as the app picks it (follow/colour.rs `dominant`): the glow and the
   * lyrics panel. AA-checked in tests/unit/data.test.ts.
   */
  colour: string;
  /** The song's length. */
  durationMs: number;
  /** Synced lines; empty shows the app's calm no-lyrics layout. */
  lyrics: LyricLine[];
  /** The lines' language (a `lang` on each line). */
  lyricsLang: string;
  /** Under the lines: "Lyrics: …". */
  lyricsBy: string;
  /** The short credit beside the players, between "“Title” by Artist" and "Credits": its parts. */
  credit: Rich[];
  /**
   * The song's sound, whole, two encodings under public/music/: Opus in WebM first, AAC for
   * Safari. Loaded only once the visitor presses play (src/demo/audio.ts). A set without it
   * plays silently, and its pages carry no Sound switch. (Named for the short clips the site
   * once played.)
   */
  clip?: { opus: string; m4a: string };
};

export type SongSet = {
  /** The songs, the first where every player starts; each on a cover of its own. */
  songs: Song[];
  /** Where in the first song every player starts (paused, on the lyrics). */
  startMs: number;
  /** The playlist the demo plays from ("Playing from"). */
  source: string;
  /** The sidebar's library: made-up playlists, each shown with one song's cover. */
  playlists: [name: string, songId: string][];
  /** The window's description for screen readers: "playing …". */
  playing: string;
  /** The credits page. */
  credits: {
    title: string;
    heading: string;
    description: string;
    lede: Rich;
    /** Each song's links on its row, if any. */
    links?: Record<string, { text: string; href: string }[]>;
    sectionTitle: string;
    lines: Rich[];
    note: string;
  };
};

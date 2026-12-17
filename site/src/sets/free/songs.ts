// The "free" song set: six tracks their artists share under Creative Commons licences (CC BY),
// the songs the site showed before the film's. The covers are the site's own drawings (none of
// the tracks' artwork is licensed), one per track. The lyrics are the artists' own, under the
// song's licence, shown only for the three Josh Woodward songs; their timings are the site's own.
// No sound: the demo plays silently, as with the other set (the clips could come back as data).
import type { LyricLine, Rich, SongSet } from "../../data/song-types";

const lines = (pairs: [number, string][]): LyricLine[] => pairs.map(([atMs, line]) => ({ atMs, line }));

const ccBy4 = "https://creativecommons.org/licenses/by/4.0/";
const ccBy3 = "https://creativecommons.org/licenses/by/3.0/";
const joshWoodward = { text: "joshwoodward.com", href: "https://www.joshwoodward.com/" };
const scottBuckley = { text: "scottbuckley.com.au", href: "https://www.scottbuckley.com.au/" };
const seabirds = "https://ccmixter.org/files/DoKashiteru/24925";
const credit = (site: { text: string; href: string }, licence: string, href: string): Rich[] => [[site], [{ text: licence, href }]];
const en = { lyricsLang: "en" };

export const set: SongSet = {
  songs: [
    {
      id: "california-lullabye",
      title: "California Lullabye",
      artist: "Josh Woodward",
      album: { title: "The Beautiful Machine", year: "2014" },
      cover: "/covers/california-lullabye.avif",
      colour: "#E8894A",
      durationMs: 54_500,
      ...en,
      lyricsBy: "Josh Woodward, CC BY 4.0",
      credit: credit(joshWoodward, "CC BY 4.0", ccBy4),
      lyrics: lines([
        [700, "But distance lost its fight"],
        [6_200, "When you laid down at night"],
        [12_010, "Without a map, you chose your heart"],
        [14_230, "Now we are one, but you're still far from home"],
        [20_450, "So let me shake away the cloudy skies"],
        [25_690, "With a California lullabye"],
        [30_700, "And when you're frozen with desire"],
        [33_650, "We'll put our toes up to the fire"],
        [36_440, "And I will sing your cares away"],
        [42_550, "And when you're frozen with desire"],
        [44_600, "We'll put our toes up to the fire"],
        [47_700, "And I will sing your cares away"],
      ]),
    },
    {
      id: "invisible-light",
      title: "Invisible Light",
      artist: "Josh Woodward",
      album: { title: "The Wake", year: "2012" },
      cover: "/covers/invisible-light.avif",
      colour: "#3E4FA8",
      durationMs: 59_900,
      ...en,
      lyricsBy: "Josh Woodward, CC BY 4.0",
      credit: credit(joshWoodward, "CC BY 4.0", ccBy4),
      lyrics: lines([
        [1_990, "You come, from outer space"],
        [7_870, "And I, I sprung out from the earth"],
        [13_500, "We lay down, face to face"],
        [19_820, "To witness our rebirth"],
        [25_790, "And I'm not leaving while you're breathing"],
        [31_800, "I won't run away"],
        [37_500, "They say it won't last, and you'll move along"],
        [40_100, "And that we're moving too fast, but I know they're wrong"],
        [43_700, "Cuz we are like invisible light in the dark"],
        [49_000, "There is an endless road on the edge of the map"],
        [52_100, "So let's pack our hats in a burlap sack and go"],
      ]),
    },
    {
      id: "she-dreams-in-blue",
      title: "She Dreams in Blue",
      artist: "Josh Woodward",
      album: { title: "Not Quite Connected", year: "2007" },
      cover: "/covers/she-dreams-in-blue.avif",
      colour: "#5B7FB8",
      durationMs: 60_500,
      ...en,
      lyricsBy: "Josh Woodward, CC BY 4.0",
      credit: credit(joshWoodward, "CC BY 4.0", ccBy4),
      lyrics: lines([
        [970, "The secret wish that none will know"],
        [3_550, "She keeps it locked up in her pale heart"],
        [11_870, "Wait for it, it's tired and it's true"],
        [22_430, "Wait for it, it's all she ever knew"],
        [33_170, "She dreams in blue"],
        [43_700, "She dreams in blue"],
        [51_870, "Wait for it, it's all she ever knew"],
      ]),
    },
    {
      // Vocals, but no lyrics on the site: they're published only under a licence we can't use.
      id: "watching-seabirds-soar",
      title: "Watching Seabirds Soar (Harmony)",
      artist: "DoKashiteru feat. Snowflake",
      cover: "/covers/watching-seabirds-soar.avif",
      colour: "#3F8F92",
      durationMs: 58_300,
      ...en,
      lyricsBy: "DoKashiteru",
      credit: credit({ text: "ccmixter.org", href: seabirds }, "CC BY 3.0", ccBy3),
      lyrics: [],
    },
    {
      id: "origami",
      title: "Origami",
      artist: "Scott Buckley",
      cover: "/covers/origami.avif",
      colour: "#D4A23A",
      durationMs: 56_000,
      ...en,
      lyricsBy: "Scott Buckley",
      credit: credit(scottBuckley, "CC BY 4.0", ccBy4),
      lyrics: [],
    },
    {
      id: "in-this-moment",
      title: "In This Moment",
      artist: "Scott Buckley",
      cover: "/covers/in-this-moment.avif",
      colour: "#B98E78",
      durationMs: 56_000,
      ...en,
      lyricsBy: "Scott Buckley",
      credit: credit(scottBuckley, "CC BY 4.0", ccBy4),
      lyrics: [],
    },
  ],
  startMs: 20_600,
  source: "Made for the demo",
  playlists: [
    ["Night drives", "california-lullabye"],
    ["Kitchen radio", "invisible-light"],
    ["Coast road", "origami"],
    ["Sunday, slowly", "watching-seabirds-soar"],
  ],
  playing: "six songs under free licences, without sound",
  credits: {
    title: "Music in the featherplay demo: credits",
    heading: "Music in the demo",
    description: "The six tracks the featherplay website shows, who made them, where they come from and the licences they're shared under.",
    lede: ["The players on the home page show six tracks that their artists share under Creative Commons licences, without sound. Thank you to them."],
    links: {
      "california-lullabye": [{ text: "The track", href: "https://www.joshwoodward.com/song/CaliforniaLullabye" }, { text: "CC BY 4.0", href: ccBy4 }],
      "invisible-light": [{ text: "The track", href: "https://www.joshwoodward.com/song/InvisibleLight" }, { text: "CC BY 4.0", href: ccBy4 }],
      "she-dreams-in-blue": [{ text: "The track", href: "https://www.joshwoodward.com/song/SheDreamsinBlue" }, { text: "CC BY 4.0", href: ccBy4 }],
      "watching-seabirds-soar": [{ text: "The track", href: seabirds }, { text: "CC BY 3.0", href: ccBy3 }],
      origami: [{ text: "The track", href: "https://www.scottbuckley.com.au/library/origami/" }, { text: "CC BY 4.0", href: ccBy4 }],
      "in-this-moment": [{ text: "The track", href: "https://www.scottbuckley.com.au/library/in-this-moment/" }, { text: "CC BY 4.0", href: ccBy4 }],
    },
    sectionTitle: "As the artists ask to be credited",
    lines: [
      ["“California Lullabye”, “Invisible Light” and “She Dreams in Blue” by Josh Woodward. Free download: ", joshWoodward, ". Licensed under ", { text: "CC BY 4.0", href: ccBy4 }, "."],
      [
        "“Watching Seabirds Soar (Harmony)” by ",
        { text: "DoKashiteru", href: seabirds },
        ", featuring “Harmony” by ",
        { text: "Snowflake", href: "https://ccmixter.org/files/snowflake/24553" },
        ". Licensed under ",
        { text: "CC BY 3.0", href: ccBy3 },
        ".",
      ],
      ["‘Origami’ by Scott Buckley - released under ", { text: "CC-BY 4.0", href: ccBy4 }, ". ", { text: "www.scottbuckley.com.au", href: "https://www.scottbuckley.com.au/library/origami/" }],
      ["‘In This Moment’ by Scott Buckley - released under ", { text: "CC-BY 4.0", href: ccBy4 }, ". ", { text: "www.scottbuckley.com.au", href: "https://www.scottbuckley.com.au/library/in-this-moment/" }],
    ],
    note: "The demo plays no sound: its clock, bar and lyrics move as the app’s would. The lengths are those of the short excerpts the site once played; the lyric timings are its own. The covers are featherplay’s own drawings, not the tracks’ artwork.",
  },
};

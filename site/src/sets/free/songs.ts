// The "free" song set: six tracks their artists share under Creative Commons licences (CC BY).
// The covers are the site's own drawings (none of
// the tracks' artwork is licensed), one per track. The lyrics are the artists' own, under the
// song's licence, shown only for the three Josh Woodward songs, every sung line in the order it's
// sung; their timings are the site's own. Each song plays whole (public/music/: the artist's
// release, levelled and transcoded), and its sound loads only once the visitor presses play.
// The players open as She Dreams in Blue sings the end of its first chorus.
import type { LyricLine, Rich, Song, SongSet } from "../../data/song-types";

const lines = (raw: string): LyricLine[] => {
  let at = 0;
  return raw ? raw.split("\n").map((row) => {
    const i = row.indexOf("|");
    at += +row.slice(0, i) * 10;
    return { atMs: at, line: row.slice(i + 1) };
  }) : [];
};

const ccBy4 = "https://creativecommons.org/licenses/by/4.0/";
const ccBy3 = "https://creativecommons.org/licenses/by/3.0/";
const joshWoodward = { text: "joshwoodward.com", href: "https://www.joshwoodward.com/" };
const scottBuckley = { text: "scottbuckley.com.au", href: "https://www.scottbuckley.com.au/" };
const seabirds = "https://ccmixter.org/files/DoKashiteru/24925";
const credit = (site: { text: string; href: string }, licence: string, href: string): Rich[] => [[site], [{ text: licence, href }]];
const jwCredit = credit(joshWoodward, "CC BY 4.0", ccBy4);
const sbCredit = credit(scottBuckley, "CC BY 4.0", ccBy4);
const jwArtist = "Josh Woodward";
const sbArtist = "Scott Buckley";
const jwLyrics = "Josh Woodward, CC BY 4.0";

const mk = (
  id: string,
  title: string,
  artist: string,
  colour: string,
  durationMs: number,
  lyricsBy: string,
  cr: Rich[],
  album?: [string, string],
  lyr = "",
): Song => ({
  id,
  title,
  artist,
  ...(album ? { album: { title: album[0], year: album[1] } } : {}),
  cover: `/covers/${id}.avif`,
  clip: { opus: `/music/${id}.webm`, m4a: `/music/${id}.m4a` },
  colour,
  durationMs,
  lyricsLang: "en",
  lyricsBy,
  credit: cr,
  lyrics: lines(lyr),
});

// The browser plays the songs. Only the static pages need the full credits and playlist copy.
export const demo: Pick<SongSet, "songs" | "startMs"> = {
  songs: [
    mk("she-dreams-in-blue", "She Dreams in Blue", jwArtist, "#5B7FB8", 317_287, jwLyrics, jwCredit, ["Not Quite Connected", "2007"],
`2130|The tiptoes on the bedroom floor
291|These quiet eyes are spinning in the dark
766|The secret wish that none will know
258|She keeps it locked up in her pale heart
832|Wait for it, it’s tired and it’s true
1056|Wait for it, it’s all she ever knew
1074|She dreams in blue
1053|She dreams in blue
817|Wait for it, it’s all she ever knew
2668|The background hum of city streets
248|And whispers from the neighbors intertwine
811|The distant glow of beacon lights are
278|Breaking through the cracks between the blinds
796|Wait for it, it’s hiding out of view
1056|Wait for it, it’s all she ever knew
1072|She dreams in blue
1053|She dreams in blue
817|Wait for it, it’s all she ever knew
4512|She opens up her weary eyes
304|The foggy cloud of vision fills the air
753|She strains to make some sense of all the
225|Abstract shapes and colors everywhere
866|But all the blue just fades away dissolving in a haze of grey
536|And lost inside her empty mind is everything she tried to find
552|And all the blue just fades away, she lost it in a haze of grey
1041|She dreams in blue
1053|She dreams in blue
817|Wait for it, it’s all she ever knew`),
    mk("california-lullabye", "California Lullabye", jwArtist, "#E8894A", 253_780, jwLyrics, jwCredit, ["The Beautiful Machine", "2014"],
`2290|The skies are cold and gray
552|The storm is on its way
570|The flat horizon, leafless trees
322|There’s nothing far as you can see, out here
744|You shiver like a waif
509|Your snow boot soles are chafed
551|You left your heart in paradise
347|You left it all to roll the dice with me
545|And I will shake away the cloudy skies
524|With a California lullabye
501|And when you’re frozen with desire
295|We’ll put our toes up to the fire
279|And I will sing your cares away
831|The sand between my toes
527|Your hands beneath my clothes
567|The memories of golden days
324|Where first we met, and parted ways so soon
722|But distance lost its fight
550|When you laid down at night
581|Without a map, you chose your heart
222|Now we are one, but you’re still far from home
622|So let me shake away the cloudy skies
524|With a California lullabye
501|And when you’re frozen with desire
295|We’ll put our toes up to the fire
279|And I will sing your cares away
611|And when you’re frozen with desire
205|We’ll put our toes up to the fire
310|And I will sing your cares away
766|I know it feels, like spinning wheels
309|Are digging you much deeper in the snow
818|Don’t worry, ’cause the winter thaws
135|And you will watch the river start to flow
920|And in that place, the empty space
309|Will fill you in a warm embrace
266|And I will hold you tight until it’s home
317|I will shake away the cloudy skies
505|With a California lullabye
501|And when you’re frozen with desire
295|We’ll put our toes up to the fire
279|And I will sing your cares away
590|Now let me take you back to paradise
520|All you gotta do is close your eyes
500|And when you’re frozen with desire
300|We’ll put our toes up to the fire
280|And I will sing your cares away`),
    mk("invisible-light", "Invisible Light", jwArtist, "#3E4FA8", 250_898, jwLyrics, jwCredit, ["The Wake", "2012"],
`769|You come, from outer space
588|And I, I sprung out from the earth
563|We lay down, face to face
632|To witness our rebirth
597|And I’m not leaving while you’re breathing
601|I won’t run away
570|They say it won’t last, and you’ll move along
260|And that we’re moving too fast, but I know they’re wrong
360|Cuz we are like invisible light in the dark
530|There is an endless road on the edge of the map
310|So let’s pack our hats in a burlap sack and go
969|Men stare, and women sigh
726|And children dart their eyes
462|We’re tall, our heads are high
526|And I won’t apologize
664|Oil and water, prince and pauper
601|Not so far apart
556|They say it won’t last, and you’ll move along
260|And that we’re moving too fast, but I know they’re wrong
360|Cuz we are like invisible light in the dark
530|There is an endless road on the edge of the map
310|So let’s pack our hats in a burlap sack and go
950|Leaves are falling, we are stalling
608|Seasons come and go
567|But winter’s chill won’t leave me ill
670|I’ll fight, and you’ll fight
550|Toothpaste and lemonade
742|Polka dots and stripes
453|You’re a dark night, and I’m the day
297|We’re a wreck, and that’s alright
894|And you’re the pin that’s sticking in
528|To me, the hand grenade
627|They say it won’t last, and you’ll move along
260|And that we’re moving too fast, but I know they’re wrong
360|Cuz we are like invisible light in the dark
530|There is an endless road on the edge of the map
310|So let’s pack our hats in a burlap sack and go`),
    // Vocals, but no lyrics on the site: they're published only under a licence we can't use.
    mk("watching-seabirds-soar", "Watching Seabirds Soar (Harmony)", "DoKashiteru feat. Snowflake", "#3F8F92", 219_715, "DoKashiteru", credit({ text: "ccmixter.org", href: seabirds }, "CC BY 3.0", ccBy3)),
    mk("origami", "Origami", sbArtist, "#D4A23A", 189_230, sbArtist, sbCredit),
    mk("in-this-moment", "In This Moment", sbArtist, "#B98E78", 199_509, sbArtist, sbCredit),
  ],
  startMs: 82_770,
};

export const set: SongSet = {
  ...demo,
  source: "Made for the demo",
  playlists: [
    ["Night drives", "california-lullabye"],
    ["Kitchen radio", "invisible-light"],
    ["Coast road", "origami"],
    ["Sunday, slowly", "watching-seabirds-soar"],
  ],
  playing: "six songs under free licences",
  credits: {
    title: "Music in the featherplay demo: credits",
    heading: "Music in the demo",
    description: "The six tracks the featherplay website plays, who made them, where they come from and the licences they're shared under.",
    lede: ["The players on the home page play six tracks that their artists share under Creative Commons licences. Thank you to them."],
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
    note: "Each track plays whole, as the artist released it, with its loudness levelled and transcoded for the web (Opus and AAC). The lyric timings are our own. The covers are featherplay’s own drawings, not the tracks’ artwork.",
  },
};

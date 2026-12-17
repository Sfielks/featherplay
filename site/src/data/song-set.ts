// Which songs the site shows. This one word is the switch: "cpk" (the film Cosmic Princess
// Kaguya! and the songs around it, the default) or "free" (six tracks under Creative Commons
// licences, the songs the site showed before). Each set is data under src/sets/<name>/: its
// songs and every text that names them (songs.ts) and Now playing's colours for its covers
// (fields.css). The build ships only the chosen set's covers. To swap, change the word, run
// the checks and deploy (site/README.md, "Swapping the songs"). A build can also pick a set with
// the SONG_SET environment variable (scripts/song-sets.mjs builds the other set that way).
export const SONG_SET: "cpk" | "free" = "cpk";

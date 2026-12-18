// Which songs the site shows. This one word is the switch: "free" (six tracks under Creative
// Commons licences, with short clips of their sound: the default) or "cpk" (the film Cosmic
// Princess Kaguya! and the songs around it, silent, kept for a later day). Each set is data
// under src/sets/<name>/: its songs, their clips if any, and every text that names them
// (songs.ts) and Now playing's colours for its covers (fields.css). The build ships only the
// chosen set's covers and clips. To swap, change the word, run the checks and deploy
// (site/README.md, "Swapping the songs"). A build can also pick a set with the SONG_SET
// environment variable (scripts/song-sets.mjs builds the other set that way).
export const SONG_SET: "cpk" | "free" = "free";

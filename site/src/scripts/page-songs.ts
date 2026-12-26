import { readSongs } from "./read-songs";
export type { Song } from "../data/songs";

// Module scripts run after parsing. Read once before the player can change the window,
// so the replica, the journey and the scene all share the same song objects.
export const songs = readSongs();

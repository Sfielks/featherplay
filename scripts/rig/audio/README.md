# Tracks the Linux rigs play

The excerpts the website's demo used to play, kept here for the rigs that need real sound:
`linux-rig-sound.yml` plays `invisible-light.m4a` and `.webm` through PulseAudio and PipeWire,
and the desktop rig (`scripts/rig/desktop/lib.sh`) plays `california-lullabye.m4a` in the window.
They're clips, shorter than the demo fixtures' whole songs: `invisible-light` is 59.9 s (the
length `linux-rig-sound.yml` checks the playback against) and `california-lullabye` 54.5 s.
The desktop rig plays its clip for every song and doesn't wait for one to end.

- "Invisible Light" (from The Wake, 2012) and "California Lullabye" (from The Beautiful
  Machine, 2014) by [Josh Woodward](https://www.joshwoodward.com/),
  [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

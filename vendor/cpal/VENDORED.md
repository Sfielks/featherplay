# Vendored: cpal 0.18.2

This is the crate as published on crates.io (without its CI files, Dockerfile and
`Cross.toml`), with one change. The workspace `Cargo.toml` swaps it in with
`[patch.crates-io]`. It's under Apache-2.0, as upstream.

1. `src/host/alsa/mod.rs`, `Host::device_by_id` (marked `featherplay patch`): an id ALSA
   doesn't list, but that names a PCM with arguments (`pulse:DEVICE="<sink>"`,
   `pipewire:NODE="<node>"`), is a device too, an output; whether it opens is known only on
   opening it, as for a listed one. Upstream looks the id up among the PCMs it lists (ALSA's
   hints and each card's `hw:`/`plughw:`), and ALSA lists the PulseAudio and PipeWire plugins
   only without arguments, so a sink the user picked (the Linux output list,
   `crates/audio/src/devices/linux.rs`) could be played only through cpal's PulseAudio host.
   That host polls the server every 100 ms for the latency, paused too, and it measured five
   times ALSA's CPU while playing (WSLg, 2026-12-18: 3.7 % and 1 % of a core playing and
   paused, against 0.7 % and 0 % through ALSA's plugin).

`Cargo.toml` is upstream's with one table added at its end: `[lints.rust] warnings =
"allow"`, so the copy builds without the warnings Cargo hides for a crates.io dependency
(`frames_to_duration` is unused on Windows).

## Why

So a chosen sound-server output plays through ALSA's PulseAudio plugin as System default
does through ALSA's `default`: alongside other programs, at ALSA's cost, with the same glitch
accounting (`CallbackClock::alsa`).

## Updating

Before moving cpal past 0.18.2, check whether its ALSA host opens a PCM it doesn't list
(`device_by_id`, or a constructor from a PCM name). If it does, drop this copy and its
`[patch.crates-io]` line and use that.

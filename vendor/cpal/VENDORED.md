# Vendored: cpal 0.18.2

This is the crate as published on crates.io (without its CI files, Dockerfile and
`Cross.toml`), with three changes. The workspace `Cargo.toml` swaps it in with
`[patch.crates-io]`. It's under Apache-2.0, as upstream.

1. `src/host/alsa/mod.rs`, `Host::device_by_id` (marked `featherplay patch`): an id ALSA
   doesn't list, but that names a PCM with arguments (`pulse:DEVICE="<sink>"`,
   `pipewire:NODE="<node>"`), is a device too, an output; whether it opens is known only on
   opening it, as for a listed one. Upstream looks the id up among the PCMs it lists (ALSA's
   hints and each card's `hw:`/`plughw:`), and ALSA lists the PulseAudio and PipeWire plugins
   only without arguments, so a sink the user picked (the Linux output list,
   `crates/audio/src/devices/linux.rs`) could be played only through cpal's PulseAudio host.
   That host used to poll the server every 100 ms for latency even while paused. It measured five
   times ALSA's CPU while playing (WSLg, 2026-12-18: 3.7 % and 1 % of a core playing and
   paused, against 0.7 % and 0 % through ALSA's plugin).

   A selected output now uses ALSA's plugin when available, with the same glitch
   accounting as System default (`CallbackClock::alsa`).

2. `src/host/wasapi/stream.rs`, `wait_for_stream_signal` (marked `featherplay patch`).
   Some Windows outputs signal the audio event every 10 ms after the client stops.
   Wait on the command and optional device-change events while stopped. Resume restores
   the complete wait set. Capture streams keep their original behaviour.

3. `src/host/pulseaudio/stream.rs` and `stream/latency.rs` (marked `featherplay patch`).
   When neither ALSA plugin is installed, the PulseAudio playback worker now waits
   on a condition variable while corked. Uncork and drop wake it. The stream driver
   still handles disconnects, and capture retains its active polling schedule.
   The condition variable test runs without a server or device. Compile it with
   `rustc --edition 2021 --test src/host/pulseaudio/stream/latency.rs` and run the test binary.

`Cargo.toml` is upstream's with one table added at its end: `[lints.rust] warnings =
"allow"`, so the copy builds without the warnings Cargo hides for a crates.io dependency
(`frames_to_duration` is unused on Windows).

## Updating

Before moving cpal past 0.18.2, check whether its ALSA host opens a PCM it doesn't list
(`device_by_id`, or a constructor from a PCM name). Also check that paused WASAPI
and PulseAudio outputs sleep until a command or device change. Run the real-device
`engine_local` tests. Drop this copy and its `[patch.crates-io]` line once all three fixes
are upstream.

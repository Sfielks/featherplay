# Vendored: opus-decoder 0.1.1

This is the crate as published on crates.io, with five changes. The workspace `Cargo.toml`
swaps it in with `[patch.crates-io]`. featherplay uses it to decode the Opus streams
(YouTube's format 251, Opus in WebM) behind symphonia's `Decoder` trait
(`crates/audio/src/opus.rs`); symphonia 0.5 has no Opus decoder of its own.

1. `src/celt/kiss_fft.rs`, `flat_fft_forward`: the forward FFT the CELT inverse MDCT runs
   (`src/celt/mdct.rs`) is `rustfft`'s, with one plan per size cached in a thread-local
   (marked `featherplay patch`). Upstream computes a naive O(N²) DFT that calls `sin_cos` in
   f64 inside its inner loop. `Cargo.toml` gains the dependency (also marked):

   ```toml
   [dependencies.rustfft]
   version = "=6.4.1"
   default-features = false
   ```

   `default-features = false` leaves out rustfft's SIMD back ends (`avx`, `sse`, `neon`),
   as the spike measured it; the scalar FFT is already far faster than needed.

   The FFTs are built by hand, not by rustfft's planner (2026-11-07): the planner can pick
   any of rustfft's algorithms for a size, so all of them were linked, 0.31 MB of the release
   exe. CELT's FFT sizes are 60, 120, 240 and 480 (the MDCTs of 240 to 1920 samples), a
   power of two times 15, so each is `GoodThomasAlgorithmSmall` over a 4-, 8-, 16- or
   32-point butterfly and a 15-point Good-Thomas of the 3- and 5-point ones. Any other size
   falls back to rustfft's `Dft`. Decoding the 212 s test track, the output differs from the
   planner's in 10,189 of 20.4 M samples, each by one 16-bit step (the planner's `RadixN`
   rounds differently); it's still 59.1 dB from libopus with the same peak difference, and
   decodes at the same speed (~110–130× realtime at opt-level "z", both, under load).

2. `src/celt/vq.rs`, `extract_collapse_mask` and `PvqDecodeInfo`: the collapse mask is a
   `u32`, as libopus's `unsigned` (marked `featherplay patch`); the callers already carried
   it as one. Upstream built it in a `u8`, but a band can have up to 16 blocks (a transient
   frame whose time resolution is raised further), so `1 << i` overflowed: a panic in any
   build with overflow checks (the tests), and in a release build bits 8-15 folded onto
   0-7. The real 251 test track hit it 595 times (2026-11-05); with the fix it decodes in a
   debug build, still 59.1 dB from libopus.

3. `src/lib.rs`, `src/celt/mod.rs`, `src/silk/mod.rs`: the decoder's PCM is `f32` (in
   16-bit scale), not `i16`, from CELT's synthesis and SILK's output through the hybrid sum,
   the mode-transition and redundancy fades and the loss concealment, so `decode_float`
   gives what libopus's `opus_decode_float` gives: not rounded to 16 bits, and not clipped
   (marked `featherplay patch`). Upstream rounded and saturated every sample to `i16`, so a
   loud master's samples over full scale (a lossy encoding of a song mastered to 0 dBFS
   rings over it) were cut flat at the decoder, before any gain could turn them down: a
   distortion heard a second into a loud song (2026-11-27; that stream peaks at 1.11 in its
   first two seconds and 1.29 later). The `i16` `decode` rounds and saturates at its end,
   as before. Against ffmpeg's libopus decode of two YouTube 251 streams: 139 dB SNR (peak
   difference 1.2e-7) for one without overs, and 80 dB (peak 0.0017) for the loud one, whose
   overs now come out as libopus's (peak 1.1094 both). Test:
   `stream_tests::overs` in the audio crate.

4. `src/celt/mod.rs`, `src/celt/bands.rs`, `src/celt/mdct.rs`: the author's debug logging that
   opens files is gone. One of those blocks had no condition, so every packet (50 a second)
   tried to open a log at a path on the author's own disk, and a second one did in every packet
   with a postfilter. Two more built a line of text for every stereo or intra packet and dropped
   it. What's left of the logging only builds text, for a few packet numbers.

5. `src/celt/cwrs.rs`, `src/celt/vq.rs`, `src/celt/bands.rs`, `src/celt/kiss_fft.rs`: less work
   and no allocation for each band (marked `featherplay patch`). U(n, k), which numbers the pulse
   vectors, is read from a table built at compile time (10.4 KB), as in libopus. Upstream worked
   out a whole row for every vector and stepped it back for each of its dimensions. A size
   outside the table still goes that way. The pulses, the folding scratch and the reordering
   scratch are on the stack, and the FFT keeps its buffers.

   With 4 and 5 a packet takes 28 µs instead of 47 (2026-12-25, opt-level 3, 20 ms stereo
   packets). The output is the same bit for bit: 28.8 M samples of a ten-minute song in stereo
   and mono at 48 and 24 kHz, the fixtures of the audio crate, and 262,797 packets out of
   damaged streams, which are refused with the same errors.

## Why

As published, the decoder was too slow to play with: a 212 s YouTube track (format 251,
138 kbps) decoded in 45–57 s, 4–5× realtime, about 20–25 % of one core while playing.
Nearly all of it was `flat_fft_forward`.

Measured on 2026-11-05 (release build, the same machine under the same load from other
builds; the full numbers are in the project's notes):

| | 212 s track | Speed |
|---|---|---|
| Published | 45–57 s | 4–5× realtime |
| Patched | 0.65 s | ~325× realtime |

The output is unchanged in quality. Against ffmpeg's libopus decode of the same file, after
dropping the pre-skip (alignment offset 0):

| Decoder | SNR vs libopus | Peak difference | Samples off by more than 0.01 |
|---|---|---|---|
| Patched `opus-decoder` | 59.1 dB | 0.079 | 2,610 of 20.4 M |
| FFmpeg's built-in Opus decoder | 58.5 dB | 0.096 | 2,690 |

That was with `decode_float` going through `i16`, so the output had 16-bit precision and
was clipped at full scale; change 3 removed both.

## Platforms

The changes are plain Rust with no OS code, so none is gated (2026-11-11); the crate
compiles on Linux as is.

| Change | Neutral or Windows | Gated? | Why |
|---|---|---|---|
| 1 rustfft FFT | Neutral | No | Pure Rust, scalar (no SIMD back ends). |
| 2 32-bit collapse mask | Neutral | No | A bug fix in the decoder. |
| 3 `f32` PCM | Neutral | No | A bug fix in the decoder. |
| 4 No logging to files | Neutral | No | Only takes code out. |
| 5 Pulse table, no allocations | Neutral | No | Plain Rust, the same output. |

Licence: unchanged, MIT OR Apache-2.0 (see `Cargo.toml`; the published crate ships no
licence files). It's a port of libopus, BSD 3-Clause (see `README.md`).

## Redo it on an upgrade

1. Copy the new `opus-decoder-<version>/` from the cargo registry
   (`$CARGO_HOME/registry/src/index.crates.io-*/`) over this folder, keeping this file.
   Delete `.cargo-ok` and `Cargo.lock` (a path dependency's lock file is never read).
2. If `flat_fft_forward` (or whatever the inverse MDCT calls) is still a naive DFT, port the
   `featherplay patch` block in `src/celt/kiss_fft.rs` and the `rustfft` dependency (the git
   history of this folder has the diff). If the inverse MDCT's sizes changed, extend `plan`
   there so none of them lands on the slow `Dft`.
   Keep change 2 unless `extract_collapse_mask` already returns a 32-bit mask.
   Keep change 3 unless the decoder's own PCM is already `f32` and unclamped: the git
   history of this folder has the diff.
   For change 4 look for `OpenOptions` in the new source: none may stay. Keep change 5 unless
   `decode_pulses` already reads a table; its test compares the table with upstream's rows.
3. Bump the `=x.y.z` pin in `crates/audio/Cargo.toml`, run the audio crate's tests, and
   measure the decode speed in a release build.

If upstream gets a fast FFT, delete this folder and the `[patch.crates-io]` entry. Sending
the fix upstream (TadeuszWolfGang/Rusopus) is the user's call.

# Vendored: i-slint-backend-winit 1.19.1

This is the crate as published on crates.io, with six active changes (3, 5, 6, 8, 9 and 10), numbered as
they were on 1.18.1 (1, 2 and 4 went with 1.19; 6 is new with 1.19; 7 came after and was
withdrawn, see below; 8 is the whole-window zoom; 9 caps animation frames at 120 a second; 10
holds a covered window's redraws). The workspace `Cargo.toml` swaps it in with `[patch.crates-io]`.

**3. No SVG renderer** (2026-11-10): `Cargo.toml` leaves `svg` out of the `i-slint-core`
   features, as the vendored `i-slint-renderer-skia` does (its change 18 says why). 1.19.1 still
   asks for `i-slint-core/svg` on every non-wasm target; without this change about 1.5 MB comes
   back into the exe. This change alone keeps the copy.

**5. One menu-event handler for Slint's menus and the tray's** (2026-11-20): muda keeps a single
   event handler per process in a `OnceLock`, so the first one set stays. Slint and `tray-icon`
   share one muda (0.21), so with upstream's code the tray's handler (set at startup) took every
   event and the search field's menu did nothing, or the other way round. `muda.rs` (marked
   `featherplay patch`) installs one dispatcher, whichever comes first: the backend's menus, or
   the app handing over the tray's choices with `set_other_menu_events` (exported from `lib.rs`).
   An id the app's hook takes is the tray's; any other goes to Slint's event loop, as upstream.
   The app calls it on Windows when the tray icon is made (`apps/featherplay/src/shell.rs`); the
   tray no longer sets a handler of its own. 1.19.1's `install_event_handler_if_necessary` still
   sets a handler that knows only Slint's menus.

**6. Windows' "Animation effects" stays the app's to read** (2026-11-26): `windows_settings.rs`,
   `motion_preference` (marked `featherplay patch`) reports no preference. 1.19.1 reads the switch
   (`SPI_GETCLIENTAREAANIMATION`) at startup (`lib.rs`) and whenever a window gains the focus
   (`winitwindowadapter.rs`) into the context's motion preference; on `Reduced` the compiled UI
   turns every `animate` off (1.19's compiler ANDs each animation's `enabled` with it) and a
   `Flickable` jumps a wheel notch instead of easing it. featherplay already reads the switch
   itself (`Theme.motion`, `apps/featherplay/src/app.rs`) and, without motion, keeps its fades,
   shorter (`ui/theme.slint`: hover, menus, pages, covers, the accent, the lyrics' lines), as
   0.6.2 on 1.18 did; its wheel filter sends notches through at once then (`src/wheel.rs`). The
   patch covers every window of the process: the main window, the mini player and the desktop
   lyrics share the context. The two callers stay as upstream, so a new copy ports one function.

**8. A whole-window zoom** (2026-12-17): `winitwindowadapter.rs` (marked `featherplay patch
   (change 8)`) keeps a process-wide zoom (`set_zoom`, `zoom`, exported from `lib.rs`) and makes
   Slint's scale factor the system's times it: where a window is made and where winit reports a
   new factor. A Slint logical pixel is then `zoom` of winit's, so the logical sizes and positions
   the backend hands winit are scaled by it (`size_for_winit`, `position_for_winit`, and the
   window's attributes before it's made). `apply_zoom(window)` moves a window that's open: it
   dispatches the new factor and a resize at the same physical size, so the window keeps its size
   on screen and its content lays out again in more or fewer logical pixels. `SLINT_SCALE_FACTOR`
   still wins over both. The app sets the zoom before its first window and calls `apply_zoom` on
   each open window when Settings > Accessibility (or Ctrl+Shift+= and -) changes it
   (`apps/featherplay/src/pages/settings/accessibility.rs`); it keeps the main window's place in
   the desktop's pixels, without the zoom (`window_place.rs`). 1.19.1 has no runtime scale
   override (only the environment variable, read once).

**9. Animation frames at most 120 a second** (2026-12-17): `frame_throttle.rs` (marked
   `featherplay patch (change 9)`): `TimerBasedFrameThrottle`'s tick is the screen's refresh
   interval, no shorter than 120 Hz's (`MAX_FRAME_MILLIHERTZ`), counted in microseconds (8.333 ms;
   upstream truncates to whole milliseconds, 4 ms at 240 Hz). On a 144 or 240 Hz screen every
   animation (a menu unfolding, a lyric line changing, a page sliding) drew its frames at the
   display's rate: at 240 Hz four times a 60 Hz screen's work, and a 4K frame that can't finish in
   a 240 Hz tick's 4.2 ms came out unevenly (the owner's 0.11.0 test at 4K 150 % 240 Hz). A first
   redraw still goes at once (the throttle asks winit before starting its timer), so a click
   answers as fast as before; only the frames of an animation after it come further apart.
   Slint's animations run on the clock, so they take as long and end where they did. Windows and
   X11 (the timer throttle); Wayland's compositor and macOS's display link pace frames
   themselves and are unchanged. Nothing changes at 120 Hz and below.

**10. A covered window holds its redraws** (2026-12-17): `winitwindowadapter.rs` (`set_covered`,
   the `covered` flag, `is_covered`, and a check in `request_redraw`) and `frame_throttle.rs` (the
   tick's check), marked `featherplay patch (change 10)`, exported from `lib.rs`. The app says
   when its main window is wholly covered by other windows but not minimised (on Windows it
   works that out itself, `apps/featherplay/src/cover.rs`; on X11 from winit's `Occluded`). While
   covered, a change still marks the window for a redraw but asks winit for none, and the
   throttle's timer stops as for a minimised window: the visualizer's and the playing mark's
   30 fps clocks (which the app stops too), the lyrics' clock and any animation cost no frames.
   Uncovered, it asks for one frame at once, which draws everything held. A WM_PAINT from the
   system still draws. Upstream 1.19.1 hands `Occluded` to the renderer only (Apple's surfaces
   use it) and keeps drawing; Windows has no such event.

Dropped on the move to 1.19 (2026-11-25):
- **1, one paint per redraw** (`frame_throttle.rs`, 2026-11-08): 1.19's `TimerBasedFrameThrottle`
  asks winit at once when idle and re-asks on its ticks only while a redraw is pending (#14282,
  "every change rendered twice on Windows and X11"), and stops while minimised or hidden. Checked
  with the perf harness (`playing-fixtures.txt`): see the 1.19 upgrade's notes.
- **2, the refresh rate read once a second**: still read on every redraw upstream, but a call costs
  1.2-2.1 µs (under 0.5 ms a second at 240 Hz).
- **4, one muda**: 1.19 asks for muda 0.21 with keyboard-types 0.8's API, the version `tray-icon`
  brings, so the exe has one copy without a change.

Withdrawn (2026-11-27):
- **7, a window redrawn for its own animations only** (`event_loop.rs`, `about_to_wait`, with
  `animated_in_last_frame` on `WinitCompatibleRenderer` reading the skia renderer's change 30):
  tried skipping a window whose last frame evaluated no running animation so the desktop lyrics
  strip's slide wouldn't redraw the main window at the display's rate (46 extra 4K frames a line
  down to 0). Withdrawn because skipping missed animations first evaluated outside a frame (a
  menu's unfold on Home), so they jumped to their end. `event_loop.rs` is upstream's again;
  nothing in this crate reads the skia renderer's change 30 record now (it stays only for
  `apps/featherplay/tests/app/desktop_lyrics.rs` offscreen). Offer upstream: keep the per-window
  flag for the instantiation too, or redraw by the tick's dirtying alone.

## Platforms

| Change | Neutral or Windows | Gated? | Why |
|---|---|---|---|
| 3 no SVG renderer | Neutral | No | A Cargo feature. |
| 5 one menu-event handler | Neutral | No | Behind `cfg(muda)`, as the module is; the app's call is Windows-only. |
| 6 no motion preference from Windows | Windows | Yes | `windows_settings.rs` is compiled for Windows only; no other platform sets the preference in 1.19.1. |
| 8 whole-window zoom | Neutral | No | Scales Slint's factor on every platform the backend runs on; at zoom 1.0 nothing changes. |
| 9 animation frames at most 120 a second | Neutral | No | In the timer throttle, which Windows and X11 use; Wayland and macOS pace frames themselves. At 120 Hz and below nothing changes. |
| 10 a covered window holds its redraws | Neutral | No | Only the app's call sets it: Windows (its own watcher) and X11 or macOS (winit's `Occluded`); Wayland never reports it, so nothing changes there. |
| 7 a window redrawn for its own animations (event loop part withdrawn 2026-11-27) | Neutral | No | `event_loop.rs` is upstream's again: skipping a window whose last frame evaluated no animation missed animations first evaluated outside a frame (a menu's unfold on Home), so they jumped to their end. The skia renderer's record (its change 30) stays, read by the desktop lyrics test offscreen; nothing in this crate reads it now. |

Licence: unchanged, see `LICENSES/` (featherplay uses Slint under the Royalty-free 2.0
licence, which allows modified copies).

## Redo it on a Slint upgrade

1. If the new version no longer turns on `i-slint-core/svg` (or lets it be turned off),
   lets an app keep its own motion preference, muda's handler no longer needs sharing
   (the new `muda.rs` dispatches to other handlers, or Slint's muda isn't `tray-icon`'s), and
   the desktop lyrics test passes without its assertion on the skia renderer's record,
   delete this folder and the `[patch.crates-io]` entry.
2. Otherwise copy the new `i-slint-backend-winit-<version>/` from the cargo registry
   (`$CARGO_HOME/registry/src/index.crates.io-*/`) over this folder, keeping this file, delete
   `.cargo-ok` and `Cargo.lock` (a path dependency's lock file is never read), take `svg` out
   of the `i-slint-core` features again (change 3), and port the `featherplay patch` blocks of
   `muda.rs` and `lib.rs` (change 5), the zoom's blocks of `winitwindowadapter.rs` and `lib.rs`
   (change 8), the frame cap of `frame_throttle.rs` (change 9), the covered window's blocks of
   `winitwindowadapter.rs`, `frame_throttle.rs` and `lib.rs` (change 10), and `windows_settings.rs` (change 6; check that no new
   caller sets the motion preference from the system, on Windows or elsewhere). Change 7 is
   withdrawn: nothing of it to port.
3. Bump the `=x.y.z` pins in the workspace `Cargo.toml`, build with the `perf-harness`
   feature and check with the harness's `playing-fixtures.txt` that a song list while playing
   paints about 30 frames a second (one per step of the playing mark), not 60.

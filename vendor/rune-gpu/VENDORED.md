# Vendored: rune-gpu at Rune cf16c6a

This is `crates/rune-gpu` of https://github.com/anomalyco/rune at the revision the player pins.
The workspace `Cargo.toml` swaps it in with `[patch."https://github.com/anomalyco/rune"]`. It's
under the MIT licence, as upstream.

Left out: the tests (`tests/`, `*_tests.rs`, `tests.rs`) and the iOS shader archives, which
none of our builds read. The macOS archives stay, since CI builds for macOS. `Cargo.toml` is
upstream's (`Cargo.toml.orig`) with the workspace's values written out, its other Rune crates
taken from the same revision, `publish = false`, and warnings allowed, as Cargo does for a
dependency.

## The change

1. On AMD cards the pictures are shown through a Direct3D 11 device
   (`src/dx12/swapchain/d3d11_present.rs`). Once a D3D12 device has drawn and presented three
   pictures, a thread of AMD's driver (`amdxc64.dll`) polls without rest and holds 0.5 to 1 core
   for as long as the device lives, also when nothing moves. A D3D12 device that never presents
   stays quiet. So D3D12 draws into one shared picture, and a D3D11 device on the same card owns
   the swap chain, copies what changed and presents it. A shared fence orders the two on the GPU.
   `swapchain.rs`, `swapchain/policy.rs`, `device/mod.rs` and `exports/surface.rs` hold the few
   lines that call it.

   Other makers' cards, the software adapter, and Linux and macOS go upstream's way. So does the
   rest of the process once any step through D3D11 has failed: that picture is drawn again and
   D3D12 presents it.

   `RUNE_D3D11_PRESENT=0` turns it off, `1` turns it on for every adapter, and `fail:N` breaks the
   Nth present of each surface, to try the way back.

The test for it needs a graphics card, so CI doesn't run it:
`cargo test -p rune-gpu --test d3d11_present`.

## When to drop it

When Rune presents this way itself, or when AMD's driver no longer polls. To check a new driver or
Rune revision, start the player with `RUNE_D3D11_PRESENT=0`, let it draw a few pictures, and look
at the processor time of an idle window. If it's near zero, remove the `[patch]` entry and this
folder. Until then a new Rune revision needs this folder copied from it again, with the change on
top.

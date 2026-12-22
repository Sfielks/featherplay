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
   the swap chain, copies what changed and presents it. Two shared fences order them on the GPU.
   `swapchain.rs`, `swapchain/policy.rs`, `device/mod.rs`, `sync/` and `exports/surface.rs` hold
   the few lines that call it.

   Other makers' cards, the software adapter, and Linux and macOS go upstream's way. So does a
   card whose D3D11 device lacks shared fences, the removal event or multithread protection.

   When a present through D3D11 fails, or the D3D11 device is lost at any other moment (a sleeping
   thread, `d3d11-removed`, waits for that), whatever D3D12 waits for is signalled, and the D3D12
   device is reported lost though it is well. Rune's host answers that in every state: it wakes,
   makes a new device and new surfaces, and draws everything again. From then on the whole process
   presents from D3D12; windows on other devices change over at their next picture. A driver reset
   takes both devices, and doesn't count against D3D11 once it has shown 60 pictures.

   `RUNE_D3D11_PRESENT=0` turns it off and `1` turns it on for every adapter. To try the way back,
   `fail:N` breaks the Nth present of each surface, and `lose:N` loses the D3D11 device right after
   it, with the copy still owed.

The test for it needs a graphics card, so CI doesn't run it:
`cargo test -p rune-gpu --test d3d11_present`.

## When to drop it

When Rune presents this way itself, or when AMD's driver no longer polls. To check a new driver or
Rune revision, start the player with `RUNE_D3D11_PRESENT=0`, let it draw a few pictures, and look
at the processor time of an idle window. If it's near zero, remove the `[patch]` entry and this
folder. Until then a new Rune revision needs this folder copied from it again, with the change on
top.

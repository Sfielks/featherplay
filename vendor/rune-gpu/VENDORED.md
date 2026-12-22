# Vendored: rune-gpu at Rune cf16c6a

This is `crates/rune-gpu` of https://github.com/anomalyco/rune at the revision the player pins.
The workspace `Cargo.toml` swaps it in with `[patch."https://github.com/anomalyco/rune"]`. It's
under the MIT licence, as upstream.

Left out: the tests (`tests/`, `*_tests.rs`, `tests.rs`) and the iOS shader archives, which
none of our builds read. The macOS archives stay, since CI builds for macOS. `Cargo.toml` is
upstream's (`Cargo.toml.orig`) with the workspace's values written out, its other Rune crates
taken from the same revision, and warnings allowed, as Cargo does for a dependency.

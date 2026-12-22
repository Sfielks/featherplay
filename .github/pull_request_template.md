## What and why

<!-- What changes for someone using featherplay, and why. Link the issue if there is one. -->

## Checks

- [ ] `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `cargo nextest run --workspace --features featherplay/probe`, `cargo nextest run -p featherplay` and `cargo test --workspace --doc`
- [ ] For new or changed strings: marked for translation, and `apps/featherplay/po/update.sh` run
- [ ] For UI changes: before and after snapshots (`cargo run -p featherplay --features probe -- --page <page> --theme dark --settle --snap <file.png>`), dark and light
- [ ] Within scope: audio only, no downloads, no telemetry (CONTRIBUTING.md)

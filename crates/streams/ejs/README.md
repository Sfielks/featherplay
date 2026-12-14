# YouTube challenge solver

Both files are unmodified assets from [yt-dlp/ejs 0.9.0](https://github.com/yt-dlp/ejs/releases/tag/0.9.0).
This release includes [the prototype helper](https://github.com/yt-dlp/ejs/pull/81)
and [TCL support](https://github.com/yt-dlp/ejs/pull/77).

SHA-256 digests verified against the [release metadata](https://api.github.com/repos/yt-dlp/ejs/releases/tags/0.9.0)

```text
0d53402acfb7633a0cef0f7721a4c6afcaf535e69b9929b3735cd91d86b4d304  yt.solver.core.min.js
e6fe4b2737342acc9d89fa5f92d396327f70e4eb440502559dd10698db4eeb92  yt.solver.lib.min.js
```

When replacing these scripts, update `EJS_VERSION` in `../src/js.rs` to invalidate
preprocessed players. Check the bundled library notices against `THIRD_PARTY.md`
and `packaging/third-party/notices.md`.

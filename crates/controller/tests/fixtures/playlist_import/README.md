# Playlist files other apps and services write

For the reader's test (`tests/it/playlist_import.rs`). The first six are from public projects
under the MIT License, whose text is in the repository's `LICENSE`; the copyright lines are
theirs. They are shortened, account names are `listener1`, and some lists have another name.

| File | What wrote it | From | Copyright |
|---|---|---|---|
| `tunemymusic-playlist.csv` | Tune My Music | [deeplearningunb/tom-ia](https://github.com/deeplearningunb/tom-ia) | Copyright (c) 2019 Deep Learning UnB |
| `tunemymusic-with-service-id.csv` | Tune My Music, with another service's ids | [KirisameLonnet/AND](https://github.com/KirisameLonnet/AND) | Copyright (c) 2024 KirisameLonnet |
| `exportify-app.csv` | exportify.app | [devvjay/csv-to-tidal](https://github.com/devvjay/csv-to-tidal) | Copyright (c) 2025 devvjay |
| `exportify-net.csv` | exportify.net | [chicks-net/data-curated](https://github.com/chicks-net/data-curated) | Copyright (c) 2025 Christopher Hicks |
| `spotify-own-data-Playlist1.json` | Spotify's data file | [FionaMacNeill/PlaylistExport](https://github.com/FionaMacNeill/PlaylistExport) | Copyright (c) 2022 FionaMacNeill |
| `takeout-playlist-old-name-videos.csv` | the form of Google Takeout, made by hand there | [looechao/YoutubeAutoSubscribe](https://github.com/looechao/YoutubeAutoSubscribe) | Copyright (c) 2024 looe chao |
| `made-music-app-utf8-cr.txt` | the Music app's form, lines ending with CR; invented songs | | |
| `made-music-app-utf16.txt` | the same in UTF-16, as iTunes on Windows; invented songs | | |
| `made-freeyourmusic.csv` | Free Your Music's columns; invented songs | | |

`searches/` is for the matching: `answers.json` has the songs that 41 searches showed, signed
out, on 24 December 2026 (title, artists, album, seconds); `wanted.tsv` the songs looked for
and the answer picked by hand; `cases.json` invented songs that are nearly, or really, the same.

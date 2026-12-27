<!--
  The hero and tiles in .github/readme/ come from the Rune probe's offscreen snapshots
  (see CONTRIBUTING.md). Use the demo fixtures only, with featherplay's own covers,
  the made-up Listener account and the CC BY songs and lyrics credited below.
  The hero shows still-lyrics at 1600 x 1037, 136 seconds into California Lullabye.
  Older pictures stay in that folder for the site, release notes and social preview.
-->

<p align="center">
  <img src=".github/readme/icon.png" width="88" height="88" alt="">
</p>

<h1 align="center">featherplay</h1>

<p align="center">
  <b>A free, native player for YouTube Music on Windows and Linux.</b><br>
  One small app plays the audio and shows synced lyrics without loading the website.<br>
  You don't need an account or YouTube Music Premium to listen.
</p>

<p align="center">
  <a href="#download"><picture><source media="(prefers-color-scheme: light)" srcset=".github/readme/button-windows-light.svg"><img src=".github/readme/button-windows-dark.svg" height="48" alt="Download for Windows"></picture></a>&nbsp;
  <a href="#linux-experimental"><picture><source media="(prefers-color-scheme: light)" srcset=".github/readme/button-linux-light.svg"><img src=".github/readme/button-linux-dark.svg" height="48" alt="Linux, experimental"></picture></a>
</p>

<p align="center">
  <a href="https://github.com/candygoogy/featherplay/releases/latest">All files and checksums</a> &nbsp;·&nbsp;
  <a href="https://featherplay.candygoogy.dev">Website and live demo</a> &nbsp;·&nbsp;
  <a href="docs/features.md">Feature guide</a> &nbsp;·&nbsp;
  <a href="CHANGELOG.md">Changelog</a>
</p>

<p align="center">
  <a href="https://rustyard.store/apps/featherplay/"><img src="https://rustyard.store/badge.svg" alt="Listed on Rustyard"></a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: light)" srcset=".github/readme/hero-lyrics-light.png">
    <img src=".github/readme/hero-lyrics-dark.png" width="100%" alt="Now playing highlights the current line of California Lullabye between the sunset cover and the Up next queue. Playback controls run along the bottom.">
  </picture>
</p>

> **Unofficial player.** Google and YouTube don't make, endorse or support featherplay.
> It uses YouTube Music's private web interface, which can change without notice.
> **If playback breaks, update first.**

## Download

Windows is the main platform. Both files run on Windows 10 and 11 (x64).

<!-- FIGURES: Update the installer link and name, both file sizes and the Get-FileHash example from the release. -->

| Windows x64 | How it works |
|---|---|
| [Installer](https://github.com/candygoogy/featherplay/releases/download/v0.11.1/featherplay-setup-0.11.1.exe) (recommended) <br>`featherplay-setup-0.11.1.exe` · 13.87 MB | Installs for your user without an admin prompt. Adds featherplay to the Start menu and Settings > Apps. Downloads updates in the background. Choose **Restart to update** when you're ready. |
| [Portable exe](https://github.com/candygoogy/featherplay/releases/latest/download/featherplay.exe) <br>`featherplay.exe` · 40.55 MB | Runs from any folder without installation and lets you know when there's an update. |

- **Windows ARM64** PCs, including Snapdragon laptops, use the files with `arm64` in
  their names on the [latest release](https://github.com/candygoogy/featherplay/releases/latest).
  The release lists the SHA256 checksum for each file.
- [Linux (experimental)](#linux-experimental) has an AppImage, a `.deb` for Ubuntu
  and Debian, an `.rpm` for Fedora and a `.tar.gz`. Both x86_64 and aarch64 need glibc
  2.35 or newer.
- **macOS (experimental)** has no download yet. You can [build it from source](docs/macos.md).

<!-- TODO(release): once the manifests in packaging/ are accepted, show
     `winget install candygoogy.featherplay` and `scoop bucket add extras` +
     `scoop install featherplay` here. -->

On Windows, uninstalling from Settings > Apps removes
[everything featherplay keeps](docs/privacy.md#removing-featherplay).

### "Windows protected your PC"

featherplay isn't code-signed yet, so SmartScreen may warn you the first time.
To check the installer, run `Get-FileHash featherplay-setup-0.11.1.exe` in PowerShell
and compare the result with the release page. Choose **More info**, then **Run anyway**
to continue, or [build from source](#build-from-source).

## Features

[Import a playlist](docs/features.md#import-a-playlist) from another service or
[replay an earlier song](docs/features.md#up-next) without losing your queue.

<table>
  <tr>
    <td width="50%" valign="top">
      <img src=".github/readme/tile-lyrics.png" width="100%" alt="The current line of Invisible Light glows beside the blue cover as the surrounding lyrics fade.">
      <h3>Follow the lyrics</h3>
      Click a line to jump to it. Synced lyrics from LRCLIB or YouTube Music follow
      the song in the cover's colour. Read along word by word, try karaoke or keep
      the words above other apps.
    </td>
    <td width="50%" valign="top">
      <img src=".github/readme/tile-library.png" width="100%" alt="Library shows five playlists in a grid with cover art and song counts, and lists them in the sidebar.">
      <h3>Find your music</h3>
      Browse Home, search, explore artists and albums or start a radio without
      signing in. Sign in for Library, Liked songs, History and podcasts.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src=".github/readme/tile-windows.png" width="100%" alt="The mini player shows five lines of Invisible Light above the cover, progress bar and playback controls.">
      <h3>Play from the Windows tray</h3>
      Choose <b>Keep playing in the tray</b> when you close the window. Click the tray
      icon for a mini player with lyrics, or use media keys, the Windows media overlay or taskbar buttons.
    </td>
    <td width="50%" valign="top">
      <img src=".github/readme/tile-sharing.png" width="100%" alt="Discord status preview for Origami with the cover, a progress bar and a Play song button.">
      <h3>Share what you're playing</h3>
      Scrobble to Last.fm, ListenBrainz or both. Show the song on Discord or
      connect Stream Deck and overlays to the <a href="#local-api">local API</a>.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src=".github/readme/tile-sound.png" width="100%" alt="The five-band equalizer with the Vocal preset selected, boosting 1 kHz and 4 kHz.">
      <h3>Shape the sound</h3>
      Pick an equalizer preset or set all five bands yourself. Change playback
      speed from 0.5× to 2× without changing pitch.
    </td>
    <td width="50%" valign="top">
      <img src=".github/readme/tile-themes.png" width="100%" alt="The Quiet hours playlist in Dark, Light and Catppuccin Mocha, side by side.">
      <h3>Choose a theme</h3>
      Start with Dark, Light or System. Try a built-in theme or
      <a href="docs/themes.md">make your own</a>. Pick an accent colour or use one
      from the cover.
    </td>
  </tr>
</table>

<details>
<summary><b>More features and shortcuts</b></summary>

### Library and playlists

- Press `Ctrl+K` to search for songs, videos, albums, artists or playlists, or paste a
  YouTube Music link. **Quick search from anywhere** works from other apps.
- Home has shortcuts to your music. In Library, filter as you type, sort A to Z
  or switch between a list and a grid of Small, Medium or Large cards.
  Keep your whole library in the sidebar, show only pins and recent visits or
  fold it to icons with `Ctrl+B`.
- Save albums and playlists, subscribe to artists, copy a song's link or open its
  artist or album. **Liked songs** keeps **Videos** separate. Unfinished podcast
  episodes resume on this PC.
- Create, copy, rename or delete playlists and reorder their songs. Drag several
  songs or albums to a playlist in the sidebar or into **Up next**.
  **Add to playlist** shows which lists already contain the song.
- Switch between Google accounts and their brand channels.

### Playback

- featherplay opens paused with your queue, song and position. Press `Space` to play
  or pause, `U` for **Up next** and `Ctrl+/` for all shortcuts. You can undo queue
  edits or save the queue as a playlist.
- Start a radio from any song. Autoplay can add similar songs when a list ends.
  Songs you add play first. Set a sleep timer to stop after a song or at the end of the list.
- **Block artist** skips songs by the main artist. Settings > Playback lets you skip
  explicit songs and songs marked **Not for me**. These filters apply to radio,
  Autoplay and playlists. Songs you choose yourself still play.
- **Play on** switches outputs on your PC or sends music to a DLNA speaker, TV or
  AV receiver on your network, with the equalizer still on.
- Start a room with **Listen together** and send friends the link or code.
  Each copy of featherplay plays the same song at the same time.

### Sound and lyrics

- **Match song volumes** is on by default. The equalizer, **Even out loudness**,
  **Skip silence** and **Crossfade** are off until you turn them on.
- **Crossfade** blends songs over 2, 5, 8 or 12 seconds. Songs on the same album play
  in order without an automatic fade. **Fade on skip** lets you fade between songs
  when you skip one yourself. **Mono** and **Balance** are in Settings > Sound.
- Press `F` for **Now playing** and `Ctrl+L` to show or hide lyrics. **Lyrics glow and depth**
  highlights the current line. **Romanize** adds the pronunciation in Latin letters
  and **Translate** adds a translation.
- If the timing drifts, choose **More > Timing > Sync by tapping**. Click each line
  when you hear it start.

### Desktop and appearance

- **Start when you sign in to Windows** opens featherplay paused. It's off by default.
  On Linux, media keys use MPRIS and the tray works where the desktop has one.
- [Themes](docs/themes.md) include Catppuccin Mocha and Latte, Dracula, Nord and
  Gruvbox Dark and Light. Custom themes use a small TOML file. Windows 11 22H2 or
  later also supports Mica and Mica Alt backgrounds with the Default theme.
- In Settings > Look, set **Zoom** from 80% to 150%, turn on **Reduce motion**
  or switch to **High contrast**.
- The **Player bar visualizer** is off by default. Choose **Bars** or **Line** and
  press `F11` in **Now playing** to see it below the cover in full screen.
- featherplay follows your system language unless you choose English or Português (Brasil).

### Stats and sharing

- **Stats** in the sidebar shows your plays by week, month, year or all time.
  If a scrobble can't be sent, featherplay tries again later.
- Discord status and the local API are off by default. [Amuse](docs/local-api.md#amuse)
  has its own switch.

</details>

The [feature guide](docs/features.md) covers the new interface and its shortcuts.
If you're still using 0.11.1, see the
[guide for that version](https://github.com/candygoogy/featherplay/blob/v0.11.1/docs/features.md).

## Why

I listen to YouTube Music every day. I wanted the features I used most in
[Pear Desktop](https://github.com/pear-devs/pear-desktop) without keeping the whole
site open in Electron. In featherplay, one small Rust program draws the window
and plays the music without loading the website. Signing in can open a browser briefly.

featherplay plays audio only, in Opus or AAC. **Prefer song versions** plays the song
in place of a music video when available. SponsorBlock skips marked intros and outros.
To watch videos, use YouTube Music itself or Pear's picture-in-picture mode.

I maintain featherplay with help from contributors. It's a young project, with
releases every few days since 3 November 2026. The code is open source under
the [MIT licence](LICENSE).

## How light?

These Windows measurements predate the new [Rune](https://github.com/anomalyco/rune)
interface. With the window minimised on the same PC, each app played a song on
repeat for 5 minutes, then paused for 3 minutes.

<!-- FIGURES: Refresh the measured version, results and method together with site/src/data/numbers.ts.
     The 18 December 2026 release build included the build keys. Keep earlier results dated
     if a test wasn't repeated. The installer size is in Download. -->

| | featherplay 0.11.0 | Pear Desktop 3.12.0 | YouTube Music in Edge 156 |
|---|--:|--:|--:|
| Memory while playing | 51 MB | 798 MB | 988 MB |
| Memory while paused | 39 MB | 782 MB | 973 MB |
| CPU while playing | 0.050 % | 0.17 % | 0.14 % |
| CPU while paused | 0.002 % | 0.05 % | 0.018 % |
| Processes | 1 | 6 to 7 | 9 to 11 |
| Start to music playing | 0.18 s | not measured | not measured |
| Download | [Installer](#download) | 274 MB | comes with Windows |

[See the method and every run](https://featherplay.candygoogy.dev/method) or
[check the Linux figures](docs/linux.md#how-light-on-linux).

<details>
<summary>Windows test conditions</summary>

Memory is the total private memory of each app's processes. CPU is a share of
the whole PC (16 logical processors, a 3840 × 2160 display at 150 %).

The featherplay results are from 18 December 2026. CPU and memory are medians of
three runs with the graphics card drawing the window. In one run with the processor
drawing it, featherplay used 21 MB while playing. Startup time is the median of
12 warm starts. The Pear Desktop and Edge results are from 1 November 2026.

</details>

## The first run

Search for a song with `Ctrl+K` and start listening. While you listen, featherplay
takes a few seconds to prepare YouTube's current player in the background.

featherplay finds the audio for most songs itself. It runs yt-dlp's scripts in
[QuickJS-NG](https://github.com/quickjs-ng/quickjs), a built-in JavaScript engine,
to answer YouTube's player challenges. For the rest, it uses yt-dlp and Deno.
On first run, featherplay downloads both in the background.
[See where the helpers come from and how featherplay checks them](docs/privacy.md#the-helpers).

### Signing in

Choose **Sign in** in the sidebar for your library, likes, History and playlists.

- On Windows, **Sign in with Google** opens Google's page beside the player in
  Microsoft Edge WebView2.
- Choose a browser such as Microsoft Edge, Google Chrome, Brave or Vivaldi. Linux
  also supports Chromium and Firefox. The button names the browser.
  **Another browser** lists other choices when available. Sign in, then close the
  browser window. featherplay saves the session and deletes the temporary profile.
- **Paste from any browser** accepts a request copied as cURL from developer tools,
  a `Cookie` header or the contents of a `cookies.txt` file.

featherplay never reads your password. It saves the session in Windows Credential
Manager, the Linux keyring or the macOS login keychain. Treat the session like a
password. **Sign out** removes it. Read [Signing in](docs/signing-in.md) before
deciding whether to use your main account.

## Coming from Pear?

Most Pear plugins have a built-in equivalent in featherplay, including scrobbling,
taskbar controls, SponsorBlock, Discord Rich Presence, synced lyrics, the equalizer,
crossfade, Skip silence, playback speed, cover colours, the visualizer, the API server
and Amuse.

**Listen together** is featherplay's version of Music Together. Window transparency
is limited to Mica and Mica Alt on Windows 11. There's no picture-in-picture or Clock
plugin. [Coming from Pear](docs/coming-from-pear.md) covers each plugin in turn.

## Linux (experimental)

Get `featherplay-x86_64.AppImage` or `featherplay-aarch64.AppImage` from the
[latest release](https://github.com/candygoogy/featherplay/releases/latest).
On x86_64, run the following in the folder where you saved it.

```sh
chmod +x featherplay-x86_64.AppImage
./featherplay-x86_64.AppImage
```

Without FUSE's `fusermount`, add `--appimage-extract-and-run`. The AppImage updates
itself in a folder you can write to. **Show in the app menu** in Settings > General
adds it to your desktop's app list and makes `featherplay://` links open it.

If you prefer a package, get the `.deb` or `.rpm` for your system and install it
with your package manager.

```sh
sudo apt install ./featherplay_*_amd64.deb      # Ubuntu, Debian
sudo dnf install ./featherplay-*.x86_64.rpm     # Fedora
```

For package updates, **Install update** opens your desktop's installer. If there's
no installer, featherplay shows the command to copy.

Sign in through your browser. Media keys work through MPRIS. featherplay has no
taskbar buttons or Mica on Linux. On Wayland, global hotkeys, the Quick search
shortcut and desktop lyrics are unavailable. Stock GNOME has no tray.

Automated tests start the AppImage, play a song and let it update itself on Ubuntu
22.04 and 24.04, Debian stable, the latest Fedora and Arch (x86_64), and on Ubuntu,
Debian and Fedora (aarch64). Few people have tried it on a real desktop yet.
[Reports help](https://github.com/candygoogy/featherplay/issues), good or bad.

[featherplay on Linux](docs/linux.md) covers ARM files, the `.tar.gz`, packages
for minimal systems and [known limits](docs/linux.md#known-limits).

## Troubleshooting

**If playback stops working, update first.** If the latest version fails too,
[open an issue](https://github.com/candygoogy/featherplay/issues) and include the text
from **Copy diagnostics** in Settings > About (Settings > Account > About featherplay
in 0.11.1).

The report includes versions, enabled services, proxy type, DNS check, the country
YouTube sees you in, recent errors and how the player found the last few streams.
It leaves out song and account names.

### Many songs "can't play", but they play in a browser or in Pear

Some smart DNS services, including NextDNS's YouTube option, route YouTube through
another country. [Check your DNS](docs/troubleshooting.md#many-songs-cant-play-but-they-play-in-a-browser-or-in-pear),
then turn off that option or enable **Look up YouTube directly** in Settings > Network.

[Troubleshooting](docs/troubleshooting.md) covers sign-in, VPNs and proxies, boxes
instead of text on Linux and what to put in a bug report. For security problems,
see [SECURITY.md](SECURITY.md).

## Privacy

featherplay sends no telemetry and has no analytics or tracking.
Your listening stats stay on your PC.
It connects to YouTube Music, YouTube and Google for music and sign-in, and to
GitHub for helpers and updates. [Listen together](docs/privacy.md#listen-together)
uses a relay to keep everyone in sync.

Other connections depend on the features you use. LRCLIB supplies lyrics.
SponsorBlock gets a hash prefix so it doesn't learn which video you're playing.
Last.fm, ListenBrainz, Discord, word-timed lyrics, Google Translate and DNS over HTTPS
are optional. [Privacy](docs/privacy.md) explains what each service receives, where
featherplay keeps its files and how to remove everything.

## Local API

For stream overlays, Stream Deck plugins and scripts, turn on **API server** in
Settings > Network. featherplay answers apps on this PC at `http://127.0.0.1:26538`
with Pear Desktop's routes under `/api/v1/` and its WebSocket events. Copy the
token from Settings and use it with every request. To see the current song, set
`TOKEN` to that value and run the following command.

```sh
curl -H "Authorization: Bearer $TOKEN" http://127.0.0.1:26538/api/v1/song
```

[The local API](docs/local-api.md) lists the routes and events, how they differ from Pear's,
and the Amuse endpoint.

## Build from source

Install Rust with [rustup](https://rustup.rs). The repository pins the version in
[`rust-toolchain.toml`](rust-toolchain.toml). On Debian or Ubuntu, install the packages
listed below first. Run this command from the repository root.

```sh
cargo build --release --locked -p featherplay
```

You'll find the program in `target/release/`. The default build includes both GPU and CPU rendering.

<details>
<summary>Linux packages, build keys and packaging</summary>

On Debian or Ubuntu, these packages cover the build and the desktop libraries Rune loads
at startup on Wayland or X11.

```sh
sudo apt-get install pkg-config clang libfontconfig1-dev libfreetype-dev libasound2-dev \
  libdbus-1-dev libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libxcb1 libx11-6 \
  libxcursor1 libxi6
```

Official builds include a Last.fm API key and secret and a Discord application ID
from `LASTFM_API_KEY`, `LASTFM_API_SECRET` and `DISCORD_CLIENT_ID`. Without them,
you can use your own Last.fm API key and enter your Discord **Custom app ID**.

If you package your own copies of yt-dlp and Deno, set `FEATHERPLAY_SIDECARS_DIR`
to their folder. For Mac builds, see [featherplay on macOS](docs/macos.md#building).

</details>

[CONTRIBUTING.md](CONTRIBUTING.md) covers the tests and a developer's setup, and
[ARCHITECTURE.md](ARCHITECTURE.md) maps the code.

## Credits

- [Rune](https://github.com/anomalyco/rune) draws the interface.
- [ytmapi-rs](https://github.com/nick42d/youtui), a Rust port of
  [ytmusicapi](https://github.com/sigma67/ytmusicapi), talks to YouTube Music.
- [yt-dlp](https://github.com/yt-dlp/yt-dlp) and its challenge solver scripts
  ([yt-dlp-ejs](https://github.com/yt-dlp/ejs)) help find audio streams. featherplay runs
  the scripts in [QuickJS-NG](https://github.com/quickjs-ng/quickjs) through
  [rquickjs](https://github.com/DelSkayn/rquickjs). yt-dlp runs them in [Deno](https://deno.com).
- [Symphonia](https://github.com/pdeljanov/Symphonia) and
  [opus-decoder](https://github.com/TadeuszWolfGang/Rusopus) decode the audio, and
  [rodio](https://github.com/RustAudio/rodio) and [cpal](https://github.com/RustAudio/cpal)
  play it.
- [LRCLIB](https://lrclib.net), [Unison](https://unison.betterlyrics.org) (from
  [Better Lyrics](https://github.com/better-lyrics/better-lyrics)) and
  [Lyrictified](https://api.lyrictified.xyz) for lyrics, [SponsorBlock](https://sponsor.ajay.app)
  for the segments it skips, and [Last.fm](https://www.last.fm) and
  [ListenBrainz](https://listenbrainz.org) for scrobbling.
- [Manrope](https://github.com/googlefonts/manrope) for headings, Segoe UI on Windows
  and [Inter](https://github.com/rsms/inter) for body text on Linux and macOS.
- Everyone who sent a pull request, a translation or a bug report.
- [Pear Desktop](https://github.com/pear-devs/pear-desktop), whose plugins set the list of what
  featherplay had to do.

The screenshots show featherplay's demo library, its own covers and a fictional account.
The music and lyrics are free to share under the following licences.

- [Josh Woodward](https://www.joshwoodward.com/) wrote "California Lullabye",
  "Invisible Light" and "She Dreams in Blue", including the lyrics.
  [Scott Buckley](https://www.scottbuckley.com.au/) wrote "Origami" and "In This Moment".
  All five are [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
- "Watching Seabirds Soar (Harmony)" by
  [DoKashiteru feat. Snowflake](https://ccmixter.org/files/DoKashiteru/24925)
  is [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).

Every crate and its licence is in [THIRD_PARTY.md](THIRD_PARTY.md).

## Licence

featherplay is free under the [MIT licence](LICENSE). There's no paid tier and no
featherplay account.

featherplay is an unofficial player for YouTube Music. It is not made by, endorsed by
or affiliated with Google or YouTube. YouTube Music is a trademark of Google LLC.

# Privacy

featherplay sends no telemetry. Its only server is the small relay for
[Listen together](#listen-together). The rest of the website is static.

The settings below are for [builds from source](../README.md#build-from-source).
See [Privacy in 0.11.1](https://github.com/candygoogy/featherplay/blob/v0.11.1/docs/privacy.md)
for the released interface.

## What featherplay connects to

- **YouTube Music and Google**, for your music, covers, streams and sign-in. Streams are
  looked up without your account; only a song YouTube restricts by age, or a lookup that hits
  YouTube's bot check on a VPN or proxy, is looked up again as your signed-in account, as
  YouTube Music's own player does (a bot-checked route stays on the signed-in lookup for 30
  minutes, or until you change your proxy or DNS setting). Signed in, a song you play for more
  than a few seconds goes in your account's History, as it does from the web player, with
  **Add what I play to my history** on (Settings > Account, on by default). Off or signed
  out, featherplay reports no plays;
- **Microsoft, or your browser's maker**, while you sign in. The sign-in window on Windows is
  Microsoft Edge WebView2, which includes Microsoft Defender SmartScreen: to check a page it
  doesn't know, it sends Microsoft the page's address and an ID of your device
  ([what Edge says about it](https://learn.microsoft.com/legal/microsoft-edge/privacy#smartscreen)).
  WebView2 also updates itself, and sends the diagnostic data you allow in Windows under
  Settings > Privacy & security > Diagnostics & feedback. **Use Microsoft Edge** and the other
  browsers open with a new profile, and can contact their maker as they do on any first start;
- **GitHub**, to download yt-dlp and Deno in the background on the first run and to update
  yt-dlp; **featherplay's site and dl.deno.land** only when GitHub can't be reached on the
  first run (on Linux, yt-dlp comes from GitHub only);
- **GitHub, for featherplay's own updates**, with Check automatically on (the default): once a
  day, and when songs keep failing to play, it asks whether a newer featherplay is out or a
  known playback problem is open, and sends nothing but the app's version. The installed copy,
  the AppImage and the `.deb` or `.rpm` copy then download the new version from the release
  (the setup, the AppImage, or the package of the same kind) into featherplay's cache, only
  from the project's release files on GitHub, and only after the release's signed checksums
  match. A package goes to your desktop's installer when you click Install update;
- **Lyrictified** (api.lyrictified.xyz, a lyrics service run by an independent developer) and
  **Unison** (Better Lyrics' community lyrics, unison.betterlyrics.org), for lyrics timed by
  the word, only with **Lyrics timed by the word** on (Settings > Lyrics or the lyrics' ⋯
  menu; off by default) and while lyrics are on screen (desktop lyrics count), at the same
  time as LRCLIB. Lyrictified gets the song's title and nothing else: not the artist, no
  cookies, no account; a title it doesn't hold is kept there, to be looked up on its side.
  Unison gets the song's YouTube video ID, and for a music video it has nothing for, once more
  the title, artist, album and length; nothing else: no cookies, no account, no name.
  Off, neither is contacted;
- **LRCLIB**, for lyrics, only while lyrics are on screen (desktop lyrics count). It gets the
  song's title, artist, album and length (for a version such as a slowed or live one also the
  original's title, with up to three of the song's artists), and in **Choose other lyrics** the
  words you search for. With **Lyrics timed by the word** on, lyrics you picked in an older version are asked
  for once more, by their number on LRCLIB;
- **Google Translate**, only while lyrics are on screen and **Translate** or **Romanize** is
  on. It gets the displayed lyric lines in batches and returns their translation in the
  app's language (or the one picked in Settings > Lyrics) or their Latin-script rendering. Results stay in memory for the session
  and are never written to disk;
- **SponsorBlock**, on by default, only for music videos and uploads (songs have nothing to
  skip). It asks by the first four characters of a hash of the video's ID, so the server
  doesn't learn which video you play;
- **Google's or Cloudflare's DNS over HTTPS**, only with Look up YouTube directly on, and only
  for YouTube's server names, and not while a `socks4://` or `socks5://` proxy is set, in
  Settings or by `HTTPS_PROXY` or `ALL_PROXY` (those lookups would go around the proxy, so
  the system looks the names up instead);
- **Last.fm and ListenBrainz**, only if you connect them;
- **Discord**, only if you turn on the status, through the Discord app you run on your own PC;
- **featherplay's relay** for Listen together, when you check an invitation, start a room
  or join one. Opening an invite link looks up the room before you confirm joining.
- **Speakers on your own network** (DLNA), for Play on speakers: a search for them on the
  local network (an SSDP multicast) only while the Play on menu is open (and never with
  Settings › Sound › Find speakers on the network off), and while playing on
  one, its control requests and the stream it fetches from featherplay. The stream is your
  music as featherplay plays it, served on your local network only, at an address with a
  random part, and only while that speaker plays. Nothing about it leaves your network.

The DNS check, which runs shortly after featherplay starts and sometimes again when YouTube
refuses songs, asks only your system's own resolver; Copy diagnostics shows what it found. The
[local API](local-api.md), off by default, sends nothing anywhere: it listens on 127.0.0.1 for
apps on your PC that have its token. The [Amuse](local-api.md#amuse) endpoint, off by default too, has no
token: while it's on, any app on your PC, and the Amuse widget's page, can see what's playing.
Other websites can't.

## Listen together

A room goes through featherplay's relay, a Cloudflare Worker run by featherplay's developer
(the code is in the repository's `relay/` folder). While you're in a room, it passes to the
others in that room: the song's YouTube video ID, title, artists, album and cover link, its
position, whether it plays, the host's next few songs, the room's settings, and the name you
typed for rooms (optional; left empty, you're "Host" or "Guest 2"). Nothing about your account
(no cookies, no tokens, no account name), no audio, and no chat. Each of you streams the song
from YouTube yourself, so a guest's plays go in their own History as usual. A guest's
featherplay also asks YouTube Music what each song of the room is, by its video ID, and only that
answer goes to Last.fm, ListenBrainz, Discord and your Stats, never what the host's
featherplay wrote.

The relay keeps a room's last state for whoever joins next and deletes everything when the room
ends. It writes no logs: Cloudflare counts requests, nothing more. Against abuse it uses a hash
of your IP address mixed with a random value that changes every day (so what it keeps isn't
your address, and can't be matched from one day to the next): to limit how many rooms one
address makes or tries, and to turn away an address that guesses codes. Rooms never see your
address: when the host removes someone, the relay keeps out that person's featherplay by a
random token it gave it for that room, not by address. Like any website, Cloudflare sees your
IP address while you're connected.

## The helpers

The helpers are [yt-dlp](https://github.com/yt-dlp/yt-dlp) and
[Deno](https://github.com/denoland/deno) (yt-dlp's JavaScript runtime), from their GitHub
releases, or when GitHub can't be reached, Deno from its own download server and, on Windows,
yt-dlp from featherplay's site. Each file is checked against a SHA256 written into
featherplay's code, and one that doesn't match is deleted, not run. A song waits for them only
if it needs them before they're there. featherplay then updates yt-dlp at most once a day, and
once more the first time a song fails after it starts,
because YouTube changes often. They live in `%LOCALAPPDATA%\featherplay\sidecars`, or
`~/.cache/featherplay/sidecars` on Linux.

If featherplay can't read its settings when it starts, or finds the file damaged, it can't know
what you chose. It says so, and scrobbling, the Discord status, adding to your YouTube history,
SponsorBlock and the update check are off until you turn them on. A proxy you had set in
featherplay isn't used then.

## Where it keeps things

Your YouTube Music session, your Last.fm session and API key, your ListenBrainz token, your user
names at those two, the local API's token and your proxy's user name and password are kept in Windows Credential Manager, or on Linux in your keyring.

| | Windows | Linux |
|---|---|---|
| Settings (including whether translation and romanization are on, any custom proxy or Discord app ID you set), the play queue with the name and ID of the playlist, album or artist it was started from (signing out keeps both unless you ask for them to go), scrobbles waiting to be sent (with your user name there, so that nobody else who connects sends them; ones from 0.11.1 or older have no name until you connect or the service gives it), the lyrics' timing and picks per song, the artists you blocked, where you stopped in podcast episodes | `%APPDATA%\featherplay` | `~/.config/featherplay` |
| Listening history for the Stats page, with the song playing now in a file of its own until it ends (stays on this PC, nothing is sent; optional one-time import from ListenBrainz) | `%APPDATA%\featherplay\stats` | `~/.config/featherplay/stats` |
| Playlist imports that aren't finished: the names of the playlists and songs in your file, what was found for them, up to 20 lines of the file that weren't songs, and a hash that tells whether you are in the same account (nobody can read your account in it). Folders in your file are left out. Each goes once all of it is in your library, or when you remove it | `%APPDATA%\featherplay\imports` | `~/.config/featherplay/imports` |
| Covers, your account's photo, library pages, suggestions for Home shortcuts, your last picks in Quick search (separately for each account and for use without one), where the last 500 songs played with Skip silence on are silent (by video ID; **Clear listening stats** leaves it), helpers and, on Windows, WebView2 sign-in data | `%LOCALAPPDATA%\featherplay` | `~/.cache/featherplay` |
| Logs of the last 5 runs: the IDs of the songs played, settings changed, times and errors. No titles, artists or names of playlists, sound devices or speakers | `%LOCALAPPDATA%\featherplay\logs` | `~/.local/state/featherplay/logs` |

A damaged settings file stays in the settings folder as `settings.toml.broken-<date>-<time>`,
with what it holds, your pins included, until you delete it. Signing out leaves it there too.
An import that can't be read stays beside the others in the same way.

Signing out of YouTube Music removes the session and the library pages. The queue, the pins, the
listening history, the unfinished imports (damaged ones too) and the older logs go only if you
turn on **Also clear the queue, pins, listening stats and unfinished imports** when it asks.
Last.fm and ListenBrainz stay connected until you disconnect them in Settings.

On Linux featherplay sets these folders at each start so that only your own user can open them.
It leaves a folder alone that is a link to another place: who can open that one is up to you. On a
file system that knows no such rights, such as exFAT, nothing keeps other users out.

Signing in with your own browser uses a temporary profile in the cache folder (on Linux, for a
Snap or Flatpak browser, a `featherplay-signin-*` folder in `~/snap/<name>/common` or
`~/.var/app/<app id>/cache`, which its sandbox lets it use), deleted as soon as the sign-in
ends, as it does when you quit featherplay (or at the next start, if featherplay was killed
meanwhile); featherplay keeps only its
YouTube Music cookies. YouTube gives featherplay an anonymous visitor ID when it looks a song up
without your account. That ID is kept in the cache folder too (`resolver/state.json`), renewed
when it's more than 12 hours old, and never sent with your account. The song links looked up in the last session are kept
there until they expire (a few hours), so songs start sooner after a restart; like every
YouTube stream link, each one contains your public IP address.

Under **Settings > General**, **Start when you sign in to Windows** or **Start when you log
in** on Linux adds the entry your system runs at sign-in. It's a `featherplay` value
under `HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run` on Windows, or
`~/.config/autostart/dev.candygoogy.featherplay.desktop` on Linux. Turning it off removes it.

**Show in the app menu** (the Linux AppImage) writes
`~/.local/share/applications/dev.candygoogy.featherplay.desktop` and the icons
`~/.local/share/icons/hicolor/*/apps/dev.candygoogy.featherplay.*`, and asks `xdg-mime` to make
it the handler for `featherplay://` links (a line in `~/.config/mimeapps.list`). Turning it off
removes all three.

## Removing featherplay

**Installed, on Windows.** Uninstalling from Settings > Apps removes everything featherplay
keeps: settings, cache, helpers, the sign-in window's data, its entries in Credential Manager,
and its entry for starting when you sign in.

**The portable exe.** Turn off **Start when you sign in to Windows** (Settings > General) if
it's on and quit featherplay. Then run `featherplay --unregister` in the exe's folder, which
removes what each start sets up: the Start menu entry, the registry key
`HKEY_CURRENT_USER\Software\Classes\AppUserModelId\featherplay.featherplay` and the icon in the
cache folder. After that, delete the exe and its two folders, and remove the Windows Credentials
whose names end in `.featherplay` in Credential Manager.

**Linux.** [featherplay on Linux](linux.md) has the steps for the AppImage and for the
`.tar.gz`.

# Security

## Reporting a vulnerability

Please report security problems privately, not in a public issue. On GitHub, open the
repository's **Security** tab and choose **Report a vulnerability**, or go straight to
<https://github.com/candygoogy/featherplay/security/advisories/new>. Only you and the
maintainer can see the report.

Say which version you used (Settings > About, or Settings > Account > About featherplay in
0.11.1), what you did, what happened and how to reproduce it if you can. Leave out your
own cookies, sessions and tokens. Use a made-up or expired value instead.

I'll reply in the report. A fix ships in a new release, and the advisory is published with
it.

## What's in scope

- The Windows installer and portable player, the Linux AppImage, archive and packages,
  and the code in this repository, including the Listen together relay.
- Credential storage. featherplay keeps your YouTube Music session, your Last.fm session
  (and your own Last.fm API key and secret if you set them), the user names for Last.fm
  and ListenBrainz, your ListenBrainz token, proxy credentials and the local API's token
  in Windows Credential Manager, the Secret Service on Linux or the macOS login keychain.
  Reading them from outside your account or making featherplay send them to the wrong
  host or write them to a file or log is in scope.
- Local data and settings. This includes lyrics choices and timing (`lyrics.json`),
  listening stats (`stats/plays-YYYY-MM.jsonl`), Quick search picks (`picked.json` in
  the account or guest cache), the position of desktop lyrics, any custom Discord app ID
  and the proxy URL. Proxy credentials stay out of logs, command lines and browser
  sign-in flags. yt-dlp receives them through environment variables.
- Starting at login. **Start when you sign in to Windows** in Settings > General sets the
  `featherplay` value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
  **Start when you log in** writes an XDG autostart entry on Linux or a launch agent
  on macOS. Making these entries run anything other than featherplay with `--autostart`
  is in scope.
- Playlist imports. Unfinished imports in the settings folder's `imports/` directory
  contain track details and matches. Search uses the signed-out catalogue. Writing a
  playlist to another account, or exposing a local file through an import, is in scope.
- Where the YouTube Music session goes. featherplay uses it for YouTube Music and two
  signed-in reads on `www.youtube.com`, to find liked videos and to check which playlists
  contain a song (`crates/ytm/src/api/liked_videos.rs` and `holding.rs`). It never gives
  the session to yt-dlp. Audio stream lookups start signed out. Age restrictions and
  YouTube's bot check can trigger a signed-in lookup (`signed_step` and `bot_check_step`
  in `crates/streams/src/chain.rs`). A bot check can keep that route signed in for
  30 minutes or until the proxy or DNS setting changes. Sending the session elsewhere
  or using it for other stream lookups is in scope.
- The browser sign-in's temporary profile. "Use Microsoft Edge" (or Google Chrome, Brave or
  Vivaldi; on Linux Chromium and Firefox too) runs that browser with a new profile in
  `%LOCALAPPDATA%\featherplay\signin-*` (Linux: `~/.cache/featherplay/signin-*`, or for a Snap
  or Flatpak browser `featherplay-signin-*` in `~/snap/<name>/common` or
  `~/.var/app/<app id>/cache`), keeps only the YouTube Music session from it and deletes the
  folder afterwards; a start deletes any that a crash left behind
  (`apps/featherplay/src/account/browser/profile.rs`). The browser first runs plainly,
  with no pipe and no switch about automation, for you to sign in and close (featherplay
  closes it after 15 minutes). On Windows it then runs headless on the profile, on a blank
  page, where featherplay asks it for the cookies over the pipe and closes it. No web page
  is open while the pipe is (`apps/featherplay/src/account/browser.rs`). On [macOS](docs/macos.md)
  Chromium browsers use the same pipe and Firefox's cookies come from the temporary
  profile on disk. On Linux featherplay reads the profile's cookie database itself
  (`crates/platform/src/linux/browsers/cookies.rs`): Chromium's values are encrypted with the
  fixed key of its basic store (`--password-store=basic`), and one encrypted with the
  desktop's keyring is refused, never decrypted. A way to make it keep more than that
  session, outlive the sign-in, read another profile than its own, or have the pipe open
  while a page is, is in scope.
- The local listeners, both off by default and bound to 127.0.0.1 and, when available,
  ::1. The local API (port 26538 by default) checks the token and loopback host and port.
  It accepts a missing `Origin`, `null` or `file://`
  (`crates/integrations/src/local_api/gate.rs`). The read-only Amuse endpoint (port 9863)
  needs no token. Any app on the PC can read what's playing while it's on. It checks the `Host` the
  same way, and of web pages it answers only the Amuse widget's origin, `https://6klabs.com`,
  matched exactly; any other `Origin` gets a 403 with no CORS headers
  (`crates/integrations/src/local_api/amuse.rs`). Reaching either from another PC, reading
  the Amuse endpoint from any other web page, controlling playback through it, or using the
  local API without its token is in scope.
- Listen together. The [relay](relay/README.md) shares song details, playback state,
  display names and room settings. Reading a private room's state without joining,
  bypassing the host's controls or exposing a participant's account credentials is in scope.
- Play on speakers (`crates/speakers`), featherplay's one listener off loopback. While a
  DLNA speaker plays, an HTTP listener on the address that reaches it (not every interface)
  serves WAV or raw PCM audio at one path with a 128-bit random token (compared in
  constant time), `GET` and `HEAD` only, four streams at most from the speaker's address and
  four from all others. The speaker's address can always take the stream; another address gets
  it only while nobody else has it. The listener closes, with every
  connection it serves, when playback leaves the speaker. The SSDP search
  runs only while the Play on menu is open, from a port of its own (nothing binds port
  1900). A speaker's description is fetched only from the address that answered the search,
  which must be a private, link-local or loopback one, and its control URLs must stay on that
  host (`crates/speakers/src/description.rs`); SOAP requests go straight to the speaker,
  never through a proxy, and no redirect is followed. Descriptions and answers are read up to
  a size cap, and one search takes 32 devices at most. Reading the stream without the
  token, getting featherplay to fetch from or send requests to another host through a
  search answer, or the listener outliving the session is in scope. Windows shows its
  firewall prompt the first time the listener opens; featherplay changes no firewall rule.
- The helpers. featherplay downloads yt-dlp and Deno on the first run and checks each file
  against a SHA256 hash pinned in its code (`crates/streams/src/sidecars.rs`), then lets
  yt-dlp update itself. A way to get featherplay to run a file that wasn't checked is in scope.
- Automatic updates. The Windows installation, writable AppImage and Linux packages
  download updates from the project's GitHub releases over HTTPS. The release's
  `SHA256SUMS.txt` must carry
  a minisign signature (`SHA256SUMS.txt.minisig`) by one of the two public keys built into
  featherplay (`apps/featherplay/keys/`), with the trusted comment `featherplay vX.Y.Z` for
  that release. The downloaded file must match its SHA256, and the version must be
  newer than the one running. The private keys never reach GitHub: releases are signed on
  the maintainer's own PC. A missing, invalid or mismatched signature means no
  download, and About says the update couldn't be verified; there's no fallback to an
  unsigned file (`crates/controller/src/updates/install.rs`). A way to make featherplay
  install a file that's unsigned, signed for another release, or doesn't match its
  checksum, or an older version, is in scope. Versions up to 0.1.2 check only the SHA256.
- The installer and uninstaller (`packaging/windows/`), including what the uninstaller
  deletes (the start entry above among it) and which processes it closes.

Out of scope:

- Problems in YouTube Music, Google sign-in, WebView2, yt-dlp or Deno themselves. Report
  those to their projects.
- Programs that already run as your user. They can read Credential Manager entries or the
  keyring like any saved password, as well as `settings.toml`, and featherplay can't
  prevent it.
- The Last.fm API key and secret built into the release. Any desktop Last.fm client has to
  ship its pair inside the program, where anyone can extract it, so they aren't secret. The
  pair belongs to an API account used only by featherplay and can be rotated. If you'd
  rather use your own, set it in Settings > Scrobbling > Last.fm API settings.

## Supported versions

Only the latest release gets security fixes. If you run an older version, update to the
latest one first.

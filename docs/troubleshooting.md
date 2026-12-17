# Troubleshooting

If playback breaks, update first: YouTube changes things, and a new version is usually the
fix. ["Windows protected your PC"](../README.md#windows-protected-your-pc) is in the README,
because most people meet it there; the README also has a short version of
[many songs "can't play"](#many-songs-cant-play-but-they-play-in-a-browser-or-in-pear).
The questions people ask before installing are answered on
[the website](https://featherplay.candygoogy.dev/#questions).

## Playback stopped working

Update featherplay first. If the latest version fails too,
[open an issue](https://github.com/candygoogy/featherplay/issues) with the text from
**Copy diagnostics**.

## Many songs "can't play", but they play in a browser or in Pear

featherplay dims them, skips them, and may say "Songs can't play: DNS reroutes YouTube." The
usual cause is a DNS service or filter that routes YouTube through its own servers in another
country, as NextDNS's YouTube option and some smart-DNS services do. YouTube then applies
that country's licensing and answers "This video is not available". A browser or Pear can
still play them, because they talk to `music.youtube.com`, which such rules tend to leave
alone.

To check, choose **Copy diagnostics** on the About page: the `DNS:` line says `normal`, or
names the addresses outside Google's own ranges that YouTube's servers resolve to, and
`YouTube's region:` is the country YouTube sees you in (often `unknown`). To fix it, either:

- turn that option off in your DNS service, then flush the DNS cache (`ipconfig /flushdns`
  on Windows, `resolvectl flush-caches` with systemd-resolved; a router can keep old answers
  for a while), or
- turn on **Look up YouTube directly** in Settings > Playback, or choose **Look up
  directly** on the notice. featherplay then asks Google's or Cloudflare's DNS over HTTPS for
  YouTube's servers only, falls back to your system's answer at once if that fails, and does
  nothing behind a proxy. Songs that need the yt-dlp helper still go by the system's DNS.

## Signing in doesn't work

- **"Not available on this PC" for a browser (Windows):** a policy on your PC turns off the
  connection featherplay uses (`RemoteDebuggingAllowed`). **Why?** explains, and another
  browser that works is offered instead.
- **On Linux, "Chrome didn't let featherplay in"** (or another Chromium-based browser): it
  kept the cookies locked with your desktop's keyring, which featherplay never asks for,
  though it starts the browser with `--password-store=basic` to keep them out of it. A
  wrapper or a policy may override that. Try Firefox, or **Paste from any browser**.
- **Nothing happens once you've signed in in a browser:** close the browser window
  featherplay opened. featherplay reads the session only once that browser has closed.
- **On Linux, "Signed in for this run only":** no keyring is running to keep the session, so
  featherplay holds it in memory until it quits and never writes it to a file. Start GNOME
  Keyring, KWallet or another Secret Service, then sign in again.

## Boxes instead of text, or a tiny window (Linux)

Boxes mean the system has no font for a script or for emoji; featherplay's log names the
packages it missed, and [What it needs](linux.md#what-it-needs) lists the Noto fonts to install. In
WSL the window opens tiny because WSL doesn't pass on Windows' display scale: set
`WINIT_X11_SCALE_FACTOR` to that scale, for example `WINIT_X11_SCALE_FACTOR=2` for 200 %.
Under WSLg the first song can also stay silent for several seconds, which is WSLg's sound.

## How do I report a bug?

[Open an issue](https://github.com/candygoogy/featherplay/issues) with what you did, what you
expected and what happened, and the version from the About page (Settings > Account > About
featherplay). **Copy diagnostics**, on
the About page, copies the versions, which services are on, the DNS check and the last
playback errors as plain text. featherplay also keeps a log, with a `crash-….txt` file for
each crash (folders under [Privacy](privacy.md#where-it-keeps-things)); **Open log folder** opens it. Cookies, tokens
and keys are masked in both, and neither names your account.

## Behind a proxy

Set **Proxy** in Settings > Playback to route featherplay through an `http://`, `https://`,
`socks4://`, `socks4a://`, `socks5://` or `socks5h://` proxy (or `host:port`, with optional
`user:pass@`). It takes precedence over environment and system proxies, applies to all HTTP
requests and yt-dlp (credentials go to yt-dlp through environment variables rather than
command-line arguments), and disables **Look up YouTube directly** while set. Unauthenticated
custom proxies also apply to the sign-in window and browser sign-in.

When **Proxy** is blank, featherplay and its helpers go through `HTTPS_PROXY`, else on Windows
the proxy Windows is set to use (Settings > Network > Proxy): the one "Automatically detect
settings" finds, else the setup script's, else the proxy set by hand. On Linux, featherplay
follows `HTTPS_PROXY` or `ALL_PROXY`.

## "YouTube wants a sign-in" or "YouTube blocked this network"

When YouTube flags a VPN or proxy IP with its bot check ("Sign in to confirm you're not a
bot"), featherplay automatically falls back to a signed-in stream lookup if you are signed in.
If you are signed out, playback stops with "YouTube wants a sign-in. Sign in or change
VPN/proxy." If YouTube still blocks a signed-in lookup on that IP, playback stops with
"YouTube blocked this network. Try another VPN or proxy." Sign in, switch VPN server, or set
another **Proxy** in Settings > Playback.

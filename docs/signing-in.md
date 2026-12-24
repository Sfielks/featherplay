# Signing in

You don't need an account to listen. You can search, browse Home, artists, albums and public
playlists, start a radio and read lyrics. Sign in for your library, liked songs, history
and playlists.

In [builds from source](../README.md#build-from-source), choose **Sign in** in the sidebar.
If you're already signed in, choose your name there, then **Switch Google account**, to see
the same options. For the released interface, see
[Signing in with 0.11.1](https://github.com/candygoogy/featherplay/blob/v0.11.1/docs/signing-in.md).

- **Sign in with Google** on Windows opens Google's own page in a small window beside the
  player, using Microsoft Edge WebView2. Above the page stands the address reported by
  WebView2, and Google's sign-in pages are marked **Google's page**. The window closes by
  itself once you're signed in, and the music plays on meanwhile.
- **Use Microsoft Edge**, **Use Google Chrome**, **Use Brave** or **Use Vivaldi** (or another
  channel of Chrome, Edge or Brave, such as Chrome Beta or Brave Nightly, or Yandex Browser;
  on Linux Chromium, Firefox, Opera, Opera GX and Brave Origin too) opens that browser itself,
  with its own address bar, your passkeys and Windows Hello, in a temporary profile, never
  your own. **Close the browser once you're signed in.** While Google's page is open it's just
  the browser, as you'd start it yourself. Once you've closed it, featherplay reads the
  cookies it kept. On Windows it starts the browser again on the same profile, headless (no
  window) and on a blank page, and talks to it over a private pipe, not a network port: it can
  only ask for that profile's cookies and for the browser to close. On Linux it reads them
  from the profile's cookie file itself; nothing talks to the browser. Either way it keeps the
  YouTube Music session, drops every other cookie and deletes the profile. If you close it
  before you've signed in, nothing is kept; if you leave it open, featherplay closes it after
  15 minutes and still reads the profile, so a sign-in you finished isn't lost.
  **Use your browser** lists the browsers featherplay found. On Linux a Snap or Flatpak
  browser works too. Its temporary profile goes in the folder its sandbox may use.
  If you have several channels of a browser installed, the stable one comes first.
  On Windows Opera isn't offered, as it starts through a
  launcher, nor is Brave Origin, which asks to check your purchase in every new profile; on
  Linux Firefox's forks (LibreWolf, Floorp, Zen) aren't for now. If no supported browser
  is installed, you'll see "None found that featherplay can open".
- **Paste from any browser** uses your browser's developer tools.
  1. Open music.youtube.com in a private window and sign in.
  2. Press F12, open the Network tab, type browse in its filter and reload the page.
  3. Right-click the browse request and choose Copy as cURL.
  4. In featherplay, choose **Paste and sign in**, then clear your clipboard.

  Close the private window after copying: a pasted session can still stop working when the
  browser it came from signs out or renews it.

  It takes **Copy as cURL** (bash or cmd) or **Copy as PowerShell** from Chrome, Edge, Brave
  or Firefox, a bare `Cookie` header, or the contents of a `cookies.txt` file, as
  cookie-export extensions and yt-dlp's `--cookies` write it; featherplay keeps only the
  YouTube cookies that haven't expired. On Linux with no browser featherplay can
  open, this option is open already.

featherplay never reads your password. It keeps the session in Windows Credential Manager
or on Linux in your desktop's keyring. The session gives the same access to your account
as a signed-in browser, so treat it like a password.
When YouTube Music renews the session cookies as featherplay loads its page, featherplay
updates the saved copy.
To remove it, choose your name in the sidebar, then **Sign out**, and **Sign out** again in
the question that follows. This also clears the library cache and removes the saved sign-in
shared by featherplay profiles on this device.

The rest stays: your settings, the queue, the pins, the listening stats, unfinished imports,
and Last.fm and ListenBrainz if you connected them. If someone else will sign in here, turn on
**Also clear the queue, pins, listening stats and unfinished imports** before you confirm. The
music stops, all of those are removed for good, and the logs of earlier runs go with them.

yt-dlp never receives your session cookies. Stream lookups run without an account.
featherplay uses your session directly only for age-restricted songs or lookups that hit
YouTube's bot check on a VPN or proxy. If you set a custom **Proxy** in Settings > Network,
WebView2 and browser sign-in go through it too. A proxy with a user name and password is the
exception: featherplay won't hand those to a browser, nor sign in around the proxy, so those
two ways say so and you paste from any browser instead.

## Is my account safe with it?

The session stays on your PC, in Credential Manager or your keyring, and the code is public.
It's still an unofficial client using YouTube Music in a way Google doesn't support; if that
worries you, sign in with a second account. To keep your password out of featherplay's
windows entirely, choose **Use Microsoft Edge** (or another browser) and sign in there.

## When it doesn't work

[Troubleshooting](troubleshooting.md#signing-in-doesnt-work) covers blocked browsers,
sign-ins that aren't picked up and sessions that last only until you quit.

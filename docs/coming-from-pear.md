# Coming from Pear Desktop

Most of [Pear Desktop](https://github.com/pear-devs/pear-desktop)'s plugins are settings in
featherplay. Plugin by plugin, as of today:

| Pear plugin | featherplay |
|---|---|
| Scrobbler | **Built in.** Last.fm and ListenBrainz, "Scrobble other media", alternative titles and artists, and your own Last.fm API key if you want one. |
| Taskbar Media Control | **Built in** on Windows: Previous, Play/Pause and Next on the taskbar thumbnail. |
| Shortcuts | **Built in.** Media keys and the system's media controls always; your own global hotkeys in Settings > Window (off by default; not on Wayland), and a shortcut for quick search from any app. |
| SponsorBlock | **Built in**, on by default: skips non-music segments in music videos. |
| Discord Rich Presence | **Built in**, off by default, with Pear's options: status text, time display, links, the Play song button, clear after a pause (after a minute by default, or right away), reconnect automatically, and an optional custom app ID. |
| Synced Lyrics | **Built in.** LRCLIB and YouTube Music's own timed lyrics, plus optional word-timed lyrics (Lyrictified and Unison), with plain lyrics as the fallback; click a line to jump to it. Three text sizes, glow and depth on Windows with the graphics card, a full-screen mode and a karaoke mode (the line sung large, the next one waiting below), the timing moved per song, other lyrics chosen from LRCLIB, desktop lyrics in a strip above other apps, and lyrics in the tray's mini player; translation into the app's language (or another of its languages) and romanization of lyrics in another script, both off by default. A setting turns lyrics off completely. |
| Notifications | **Built in.** Track-change notifications, off by default (Settings > Window). |
| Custom Output Device | **Built in.** Pick the device in Settings > Sound; if it disappears, playback pauses and moves to the default one, or plays on there with Keep playing when the output device changes. Speakers on your network (DLNA) are there too, and in the player bar's Play on menu. |
| Exponential Volume | **Built in.** The volume slider follows a perceptual curve. |
| Precise Volume | **Built in**, as Volume step (Settings > Playback): 1, 2, 5 or 10 % for each turn of the mouse wheel over the player bar or press of Up or Down. The volume shows above the slider, or above the bar in a narrow window, while it changes. |
| Disable Autoplay | **Built in.** featherplay restores your last session paused and never starts playing by itself. |
| Video Toggle | **Built in.** Audio only, always, plus "Prefer song versions" (plays the song instead of its music video) and "Skip non-music in radio". |
| Album Color Theme | **Built in**, and the default: the accent comes from the current cover (Settings > Window > Accent: From the cover, a fixed colour or a custom one). Settings > Window > Theme adds six colour themes and your own; see [Themes](themes.md). |
| Ambient Mode | **Built in**, from the cover, as there's no video: Now playing sits on the cover's colours, blurred into a soft field, and the player bar carries them on every page while a song plays. |
| Transparent Player | **Partly**, on Windows 11 (22H2 and later): Mica and Mica Alt tint the window with your wallpaper (Settings > Window > Background). No Acrylic window and no opacity setting. |
| Blur Navigation Bar | **Built in**, as Frosted glass (Settings > Window), on by default on Windows with the graphics card: the player bar, menus, search suggestions, dialogs and Up next blur what's behind them. |
| Album Actions | **Built in.** The album page's ⋯ menu: Like all songs, Remove likes, Dislike all songs, Remove dislikes. |
| Skip Disliked Songs | **Built in**, on by default, as "Skip songs I've disliked" (Settings > Playback). A song you pick yourself still plays. |
| Equalizer | **Built in**, off by default (Settings > Sound): five bands with Bass, Treble and Vocal presets, or your own. |
| Audio Compressor | **Built in**, off by default, as "Even out loudness" (Settings > Sound): Light, or Strong with Pear's settings. |
| Skip Silences | **Built in**, off by default, as "Skip silence" (Settings > Playback): the start and end of a song, or everywhere (silences of 2 s or more inside a song shortened). |
| Crossfade | **Built in**, off by default (Settings > Playback): 2, 5, 8 or 12 s, equal power, from where the music ends. Never between songs of one album; Next and Previous cut unless Fade on skip is on. |
| Playback Speed | **Built in** (Settings > Playback and the player bar): 0.5× to 2×, with the pitch kept. |
| API Server | **Built in**, off by default, as the [local API](local-api.md): Pear's port, routes and WebSocket, with a token from Settings. |
| Amuse | **Built in**, off by default: [the same endpoint](local-api.md#amuse) on port 9863, for the Amuse widget. |
| Tuna OBS, Lumia Stream | Not as such: overlays, bots and scripts can read the [local API](local-api.md) instead. |
| In-App Menu, Navigation, Unobtrusive Player, Performance Improvement | Not needed: featherplay has its own window, menus and back and forward buttons, and nothing to tune. Closing the window can keep it playing in the tray. |
| Do Not Track, Auth Proxy | Not needed: featherplay has no telemetry. |
| Video Quality Changer, Captions Selector | Not needed: there is no video. |
| Visualizer | **Partly**, off by default: Settings > Window > Player bar visualizer draws Bars (the spectrum) or Line (the waveform) in a lane of its own in the player bar, and as the stage's floor under the line in karaoke. No full-window visualizer. |
| Picture-in-picture, Clock | Later. |
| Music Together | **Built in**, as Listen together: start a room from the song menu and send its link or code. Everyone in it hears the same song at the same moment, each featherplay playing it from its own account; only the host pauses and skips, unless the host lets everyone. Only the room's state goes through featherplay's relay ([Privacy](privacy.md#listen-together)). |

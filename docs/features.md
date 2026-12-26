# What featherplay does

This guide covers the Rune interface in [builds from source](../README.md#build-from-source).
If you installed 0.11.1, see the [guide for that version](https://github.com/candygoogy/featherplay/blob/v0.11.1/docs/features.md).
[Coming from Pear Desktop](coming-from-pear.md) compares the controls by plugin.

## Find your music

- Without an account, you can search, browse artists, albums and public playlists, start a
  radio and read lyrics. Sign in for your Library, likes and History across devices.
- On Home, resume the song you left off on or click its cover to open Now playing. Browse
  your shelves or switch to **New releases**, **Charts** or **Moods & genres**.
- When you're signed in, Home's **Shortcuts** start with Liked songs and any existing pins.
  Settings > Look lets you hide the row or turn off **Suggest from what you play**,
  which adds recent plays and items from your library.
  When there are more than fit, they come in pages. Your pins are first. **Move left** and
  **Move right** in the menu of a pin take it past the end of a page, too.
- Search (`Ctrl+K`) opens on **All**, with a top result when YouTube Music provides one.
  Filter by songs, videos, albums, artists or playlists. Videos play as audio.
  You can also paste a YouTube or YouTube Music link.
- On an artist page, choose **Radio** or open **More** and choose **Start radio** to
  start a station from the artist’s top songs.
- **Quick search from anywhere** (Settings > Keyboard) opens a small search box over the app
  you're using. Turn it on and press `Ctrl+Alt+K`, or set your own shortcut. Press `Enter`
  to play a result, `Shift+Enter` to queue several picks in order, or `Ctrl+Enter` to open
  the result in featherplay. Before you type, it offers your last five picks, which stay on
  this device, separately for each account and for use without one. If the main window already has focus or your desktop can't
  show the box, the shortcut focuses the main search field.
- In the song menu (⋯), play a song next, add it to the queue or a playlist, start a radio,
  copy its link, or go to its artist or album (by [Sfielks](https://github.com/Sfielks),
  [#41](https://github.com/candygoogy/featherplay/pull/41)).
- Save albums and songs to your library, subscribe to artists, and save playlists with the
  bookmark beside Play or from the playlist menu. Library has Playlists, Albums, Songs, Podcasts, Liked songs and Artists.
  Filter as you type or sort A to Z or Z to A. Turn on **Show library as a list** in
  Settings > Look to switch from cards to rows (by [Sfielks](https://github.com/Sfielks),
  [#33](https://github.com/candygoogy/featherplay/pull/33)).
- **Liked songs** also has the videos you liked that aren't songs, when there are any: choose
  **Videos** above the list. **Play**, **Shuffle**, Find and sorting go by the list you see, so
  playing your songs never plays a video.
- In Library, `Ctrl` and a click picks several cards or songs, `Shift` and a click a range,
  and `Ctrl+A` all of them. Play them, queue them or add their songs to a playlist, or drag
  cards to the pins in the sidebar. **Remove** or `Delete` takes albums, artists and saved
  playlists out of your library, one or several at once, with **Undo**. The message says if
  some couldn't be removed. Your own playlists stay. Type the start of a name to go to it.
- Rest on **Add to playlist** in the song menu, or press it, for a small menu beside it: up to
  six of your own playlists, the one you last added to first, and **New playlist…**. With more
  than six it shows five and **All playlists…**. `Right` goes in, `Left` or `Escape` back. In a
  window less than 800 wide the row opens the list with all of them.
- **Add to playlist** ticks the playlists that already have the song, and choosing one of
  them adds nothing. With several songs it says which playlists have some of them, and those
  get only the others. YouTube tells of about 200 playlists; one beyond that has no tick, and
  more than 30 songs at once get none. A song that was added as its music video may lack its
  tick until you have opened that playlist.
- Choose **New playlist** in Library or from **Add to playlist**. Use **Playlist menu** to
  rename or delete your own playlists.
- **Copy to a new playlist…** in the menu of a playlist, also of someone else's and of **Liked
  songs**, makes one of your own with the same songs. Keep their order, turn it round, or sort
  by title or artist. featherplay reads about the first 5,000 songs of a list and says before
  the copy if there are more, and afterwards how many arrived. The copy doesn't follow changes
  to the original, and the message has **Undo**.
- **Import playlists…**, under **+** in Library, brings playlists from other services as a file
  (CSV, TXT, JSON or M3U, up to 10 MB). You can also drop the file anywhere on the window. The
  page says step by step how to get the file from Spotify, Apple Music, Deezer, TIDAL, Amazon
  Music, SoundCloud, Qobuz or Pandora, and how to bring playlists from another account. Pasting a
  link of one of these services into the search opens its steps; the link itself is not sent
  or kept. The buttons there open the pages of the services, and of tools that others run.
  featherplay looks for one song after another, about a second each, while you listen or do
  something else. Without a connection it waits, and goes on by itself. Songs it isn't sure about are under **To check**: **Choose** the right
  answer, press its cover to listen first, search with your own words, or leave the song out.
  `1` to `5` choose an answer from the keyboard. **Create playlist** adds the songs to your
  account in the order of the file, up to 5,000, and names those that didn't arrive. If the
  new playlist can't be read, the import says so, stays, and looks again by itself. A song
  that is in the playlist is changed there. An import that isn't finished stays at the top of
  Library, and goes on only in the account it was made in. The songs are searched without your account, and listening to
  an answer counts nowhere: not in your history, your stats or Last.fm.
- A video that isn't music, added from its link, stands in the playlist like a song. Songs that
  are gone or not available where you are stay out, and the end of the list says how many.
- **Find in playlist** (`Ctrl+F`) filters the list by title, artist and album, and marks in
  each row what it found. Sort by title, artist or date added when available.
  Use **Select** beside one or more songs, then **Selected** to play them next, add
  them to the queue or add them to a playlist. On your own playlists you can remove the
  selection with Undo, or switch to **Custom order** and choose **Move up** or **Move down**.
- Drag a song, an album or an artist onto one of your playlists in the sidebar to add the
  songs, or onto **New playlist** to begin one with them. A song let go on **Liked songs** is
  liked. Adding to a playlist has **Undo**. **Like** for a picked song and **Add to
  playlist** in the menu of a sidebar row do the same without a drag. The song stays picked,
  and once it is liked, the button is **Remove likes**. If only some of the songs were added, the message says how many. Let a card go among the pins to pin it there, and
  drag a pin to another place. With only pins and recent in the sidebar, rest on **Show the whole
  library** to reach the other playlists. The short list is back once you let go.
- The sidebar lists your library under **Playlists**, **Albums** and **Artists**: pins first,
  then what you played lately, then the rest. **Show only pins and recent** beside them makes
  it a short list, and the same button brings everything back. featherplay remembers what you
  chose. Folded, the sidebar shows the same list as covers.
- In **Up next**, drag songs into order, remove them or clear the queue. **Save** makes the
  queue a new playlist (Private, Unlisted or Public). `Ctrl`+click, `Shift`+click or `Space`
  picks several songs to move or remove together. From the keyboard, `Enter` plays a song,
  `Alt+↑` and `Alt+↓` move it and `Delete` removes it. What you put next with **Play next**
  stays next, in your order, also when you turn shuffle on or off or more of a long playlist
  arrives. Drag songs, albums or playlists from a page between two of its songs, or onto the
  **Up next** button to add them at the end. If nothing plays, the first of them starts.
  **Clear** beside **Added by you** or the earlier songs clears only those. After you add
  or remove songs, clear them or move several, **Undo** or `Ctrl+Z` takes that back while the
  message shows over the player bar, until you change the queue again. `U` opens and closes
  **Up next**. If more of a list can't be loaded, **Try again** stands at its end.

## Listen

- A song you press says at once that it's starting, then that it plays or is paused, or that it
  couldn't start. You see it in every list and on the album or playlist you started.
- Start a radio from a song, or turn on **Autoplay similar songs when a list ends** in
  Settings > Playback. Songs you add to the queue play before Autoplay's.
- **Repeat the list** plays what you chose again: a playlist, an album, a mix or a single song,
  with what you added to the queue. A radio adds nothing then, and Autoplay's songs wait until
  you turn it off. **Repeat this song** stays on the one that plays.
- Synced lyrics from LRCLIB or YouTube Music follow the song. Click a line to jump to it.
  Scroll to read ahead, then choose **Back to the line** to follow the song again. Turn off
  **Show lyrics** to stop lyric lookups. For remixes, live recordings and sped-up versions,
  featherplay checks LRCLIB's timing against the original, and for slowed and sped-up versions
  YouTube Music's too. If only the original's timing is available, you can still read the words
  or use **Sync by tapping**.
- **Lyrics timed by the word** (Settings > Lyrics or the Lyrics menu, off by default)
  highlights each word or syllable as it's sung. Turning it on lets featherplay ask
  Lyrictified and Unison for word timings. Lyrics can update as those services answer.
  featherplay checks them against the song's lines when it has a match to compare.
  See [Privacy](privacy.md) for what each service receives.
- **Lyrics glow and depth** (Settings > Lyrics or the Lyrics menu, on by default) adds
  a soft glow in the accent colour to the line being sung.
- **Translate** adds a translation under each line. **Romanize** adds Latin letters for
  lyrics in another script. Both are off by default. Turn them on in the Lyrics menu or
  Settings > Lyrics. While Translate is on, **Translation language** lets you follow the
  app's language or pick another of its languages.
- In the Lyrics menu, change the text size (`Ctrl+=` and `Ctrl+-`, or `Ctrl+0` for the usual
  one), move the lines half a second sooner or later,
  or choose other lyrics from LRCLIB. The timing and lyrics choice are saved for the song.
- **Sync by tapping** in the Lyrics menu fixes timing that drifts during a song. Click each
  line as you hear it start. One click shifts the lines. A second at least 30 seconds away
  also adjusts their speed, and a third over at least a minute reaches that of “super slowed”
  songs. Click a line again to replace that mark. `Enter` always marks the next line while you
  can see it, whichever line has the focus. Choose **Done** to finish or **Reset** to put the
  song back on time. Your timing also applies to the mini player, desktop lyrics and karaoke.
- **Full screen** (the button on the song's page, in a narrow window under **More** there, or
  `F11`) gives the song and its lyrics the whole screen.
  After three seconds of inactivity the controls hide, and the player
  bar visualizer stays if you use it. Move the pointer, tap or press `Tab` to bring them
  back. Press `Esc` to close an open menu or leave full screen.
- For synced lyrics, **Words alone** in the page's **More** menu (or `W`) leaves the cover
  out. In full screen that is karaoke: only the line being sung, large, and the next line
  below it. Three dots take its place in a break of ten seconds or more, also after the
  last line.
- **Desktop lyrics** (Settings > Lyrics, the Lyrics menu or the tray menu, off by default)
  shows the current and next lines above other apps, word by word when the lyrics have times
  for the words. Drag it anywhere. Point at it for its size, the lock that lets clicks
  through, and the way back to featherplay.
  This option is unavailable on Wayland, and Settings says why.
- A sleep timer (off until you turn it on in Settings > Playback) adds a row to **More** in
  the player bar and to the tray menu: pause in 15, 30 or 45 minutes or an hour, or at the end of the song,
  album or playlist, with the music fading out first. In a room, a guest's timer pauses only them.
- Songs play YouTube Music's Opus stream, which sounds better than AAC at about the same data
  use (Settings > Sound > Streaming quality switches to AAC). A video YouTube dubs into other
  languages plays its original audio, whatever language your account or the app is in.
- A music video with a song version plays as the song, so there are no skits or intros; radio
  leaves out user uploads and podcast episodes, and SponsorBlock skips the talking in the
  music videos that remain.
- It opens paused, with your queue, song and position, and never starts on its own.
- **Not for me** in the song menu marks a song as disliked on YouTube Music. Choose **Remove
  “Not for me”** to undo it. **Skip songs marked “Not for me”** in Settings > Playback passes
  over them unless you pick one yourself.
- **Block artist** in the song menu (with Undo) skips songs by that main artist in radio,
  autoplay, Up next and playlists. Featured appearances and songs you pick still play.
  **Skip explicit songs** does the same for songs marked explicit by YouTube Music.
  In Settings > Playback, **Blocked artists** lists
  the artists you can unblock. Nothing is sent to YouTube. In a Listen together room a guest
  hears the host's songs anyway.
- If the output device you picked goes away, playback pauses and moves to the default one;
  with Keep playing when the output device changes (Settings > Sound) it plays on there.
  The volume follows a curve that matches how loudness sounds, in steps you choose, and the
  mouse wheel anywhere over the player bar sets it. Rest on the speaker for its slider, or drag
  the speaker itself up or to the right for louder. A click on it mutes.
- **Proxy** (Settings > Network > Proxy) routes requests through a custom `http://`,
  `https://`, `socks4://`, `socks4a://`, `socks5://` or `socks5h://` proxy instead of your
  system proxy, keeping any proxy username and password in your system credential store and
  masked in Settings. They go when you set another host.
  **Look up YouTube directly** (Settings > Network) asks Google's or Cloudflare's DNS over
  HTTPS for YouTube's server names when a DNS filter reroutes YouTube. Behind a proxy it has
  no effect and can't be changed, as the proxy finds the servers.

## Shape the sound

All off until you turn them on, except Match song volumes.

- An equalizer with Bass, Treble and Vocal presets, or five bands of your own, and Even out
  loudness, a compressor, Light or Strong (Settings > Sound). Moving a band of a preset makes
  it your own curve. **Bring back** returns the curve you had before, until you leave Settings.
- Match song volumes turns songs YouTube measured as louder down to the same level, as YouTube
  Music's own player does (Settings > Sound).
- Skip silence trims the silence at a song's start and end, or also shortens long silences
  inside it (Settings > Playback).
- Crossfade over 2, 5, 8 or 12 seconds, never between songs of one album (Settings >
  Playback). Songs of one album played in order join with no gap, as on the record.
- Playback speed from 0.5× to 2×, at the same pitch (**More** in the player bar, or
  Settings > Playback). In a Listen together room, speed and crossfade are off for everyone
  while someone listens along. Your own come back afterwards.
- **Mono** plays both channels in each ear, for one earbud or hearing on one side.
  **Balance** moves the sound toward the left or right. Both are in Settings > Sound.
  **Volume step** (1%, 2%, 5% or 10%) is in Settings > Playback.

## Fits into Windows

- Media keys and the Windows media overlay work, with the cover, title and artist, and the
  taskbar thumbnail has Previous, Play and Next.
- Left-click the tray icon for the mini player and its lyrics. Press **Keep on top** in it to
  drag it somewhere else. It opens there from then on, also after a restart, until you drop it
  near its usual corner again. On Linux, choose its corner under Settings > General >
  **Mini player opens at** instead.
- Right-click the tray icon for the tray menu. Under Settings > General > **When I close the
  window**, choose **Ask**, **Close featherplay** or **Keep playing in the tray**. The first
  time it goes there, a notification says how to get it back and how to quit.
- Press `Ctrl+/` to see the shortcuts. Under **From any app** it also has the media keys and
  the global hotkeys that are on, as you set them.
- With no control focused, `Space` plays and pauses,
  `Left` and `Right` seek five seconds and `Up` and `Down` change the volume.
- `Ctrl+Left` and `Ctrl+Right` change song, `Ctrl+S` shuffles and `Ctrl+R` steps through
  Repeat. `Ctrl+L` shows or hides lyrics when enabled. Where the window has no
  room for both, showing them closes **Up next**. `Ctrl+M` toggles the mini player.
- `F` opens and closes the song's page. On it, `W` leaves the words alone and `T` shows
  their translation.
- `Ctrl+B` folds or unfolds the sidebar, `Ctrl+K` searches, `Ctrl+F` focuses the filter
  in Library or a playlist, and `Alt+Left` goes back. On Linux, `Ctrl+Q` quits.
- In Settings, `Ctrl+F` or `Ctrl+K` goes to its search and `Alt+1` to `Alt+9`, `Alt+0` and
  `Alt+-` open its sections. `Up` and `Down` go through the sections, `Right` or `Enter` goes
  to the settings, and `Escape` goes back. Opening a section
  ends a search. In a narrow window the sections are in the menu at the title.
- **Start when you sign in to Windows** in Settings > General is off by default. Turn it
  on to open featherplay paused when you sign in. With **Start in the tray** it shows
  only the tray icon.
- The window remembers its size and position. It can be as narrow as 480 pixels. As
  it gets narrower the sidebar folds to icons, then to a menu, and **Up next** opens over
  the current page until you close it.
- **Track notifications** are in Settings > General, and **Global hotkeys** in Settings > Keyboard. If
  another app already uses one of the keys, Settings says so and you can record another. The
  others work meanwhile. On
  Linux, media keys go through MPRIS, and the tray works where the desktop has one.
- **Show in the app menu** (Settings > General, the Linux AppImage only), off by default, adds
  featherplay and its icon to your desktop's apps and makes it open `featherplay://` links;
  the entry follows the AppImage if you move it. If AppImageLauncher or Gear Lever already
  added it, the switch says so and leaves their entry alone. On Linux, a first start follows
  the desktop's light or dark style (**Appearance**: System).
- Updates come signed from the project's releases: the installed copy and the Linux AppImage
  download the new version and offer **Restart to update**; a copy from the Linux `.deb` or
  `.rpm` downloads the newer package and offers **Install update**, which opens it in your
  desktop's installer while featherplay keeps playing (with no installer, it shows the `apt`
  or `dnf` command to copy).
- **Draw with** (Settings > General) lets you choose **Graphics card** (the
  default) or **Processor** while music plays. The setting names the one that
  draws the window. Without a graphics card, the player uses the processor.
  When the card drops out for a moment, as during a driver update, the windows return to it
  by themselves. While it is gone, the processor draws them.
  On Linux this choice applies to the main window. Detached windows use Rune’s GPU path.
- **Frosted glass** softly shows the page through the player bar, menus, dialogs and Up next.
  On Windows the mini player and quick search have it too, with the Default theme and a solid
  background.
  You can turn it on or off while the app is running. It needs a compatible graphics card and respects contrast and transparency settings.

## Keep track and share

- **Listening stats** in the sidebar shows your plays on this PC by week, month, year or all
  time. See your listening time, top songs, artists and albums, when you listen by hour and
  weekday, and moments. Under **Settings > Scrobbling**, turn off listening stats, clear them,
  or bring in your past listens from ListenBrainz.
- Scrobble to Last.fm, ListenBrainz or both, with clean titles and artists. Plays that
  couldn't be sent go later, to the account that heard them. **Change token** replaces your
  ListenBrainz token. The old one stays in use until ListenBrainz accepts the new one.
- Turn on **Discord status** under Settings > Discord to share what you're playing.
  **Custom app ID** lets you show your own application's name. **Clear after a pause**
  removes the song from your status after a minute by default.
- A [local API](local-api.md) for Stream Deck plugins, stream overlays and scripts, and
  [Amuse](local-api.md#amuse) support for the Amuse widget are both off until you turn them
  on in Settings > Network.
- Choose **Listen together** in Settings > Playback or the song menu to start a room or
  join one with an invitation. Share the link with **Copy invite link**, or **Read out the
  code**. As the host you can remove somebody with the small button on their picture, and lock
  the room. Under Settings > Playback you also choose what your rooms start with: who can pause
  and skip, and whether songs that someone can't hear are skipped. If a guest's headphones or
  speaker go away, only they are paused, until they choose Play or **Catch up**. A guest who
  puts headphones on stays with the room.
- Your name in the sidebar opens a menu with your Google account's channels, **Switch Google
  account** and **Sign out**. Signed in,
  what you play goes in your account's History, as on the web and the phone. Turn this off
  under Settings > Account > **Add what I play to my history**.

## Make it yours

- **Settings > Look** lets you choose Dark, Light or System to follow the desktop.
  Under **Theme**, choose Default, Catppuccin Mocha or Latte, Dracula, Nord, or Gruvbox Dark
  or Light. [Themes](themes.md) also explains custom TOML
  themes and accents (by [babaruh](https://github.com/babaruh),
  [#28](https://github.com/candygoogy/featherplay/pull/28)).
- The title bar is integrated by default where supported. Choose **System** under
  **Settings > General > Title bar** to use the desktop's title bar instead. It changes while
  the player is open. On Windows 11 22H2 or later, **Settings > Look > Background** offers
  **Solid** (the default), **Mica** and **Mica Alt**. To tint the window
  with your wallpaper, use the Default theme, choose **Graphics card** under **Draw with**
  and select a Mica background. The background changes while the player is open. Windows contrast themes
  and turning off Windows transparency effects both give you a solid background.
- **Player bar visualizer** (Settings > Look) is off by default. Choose **Bars**
  for the spectrum or **Line** for the waveform. It stands on the seek line,
  behind the controls. It hides when you reduce motion or play on a network
  speaker (by [babaruh](https://github.com/babaruh),
  [#27](https://github.com/candygoogy/featherplay/pull/27)).
- In Settings > Look, **Zoom** scales the main window's contents
  from 80% to 150% in steps of 10. Use `Ctrl+Shift+=` and `Ctrl+Shift+-` to zoom in and out,
  or `Ctrl+Shift+0` to return to 100%. **Reduce motion** can follow the system or stay on
  or off. **High contrast** is black and white, dark or light as Appearance says.
- **Card size** in Settings > Look sets Compact, Standard or Large cards.
- **Language** in Settings > General follows the system by default. Choose English or
  Português (Brasil) to switch immediately. Untranslated text appears in English.
- Use **Search settings** on the Settings page to search across tabs. Music search also
  suggests settings unless you turn off **Show settings in search suggestions** in
  Settings > General.

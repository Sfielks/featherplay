//! Every setting, once. The page, the search, the suggestions in the music
//! search and the tests all go through this list. What a row holds is in
//! `rows`, by its name.

use featherplay_platform::{Feature, supports};
use featherplay_store::ColourTheme;

use super::State;
#[cfg(not(feature = "probe"))]
use super::update::downloads;

#[cfg(feature = "probe")]
fn downloads() -> bool {
    true
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tab {
    #[default]
    Playback,
    Sound,
    Lyrics,
    Scrobbling,
    Discord,
    Look,
    Window,
    Network,
    Account,
    About,
}

pub(super) struct Entry {
    pub name: &'static str,
    /// What it does, unless its state says more.
    pub text: &'static str,
    /// What people type for it, besides what it says.
    pub words: &'static str,
    /// The setting that has to be on for this one to do anything.
    pub under: &'static str,
    /// Among the suggestions of the music search.
    pub offered: bool,
}

const fn row(name: &'static str) -> Entry {
    Entry {
        name,
        text: "",
        words: "",
        under: "",
        offered: false,
    }
}

impl Entry {
    const fn text(self, text: &'static str) -> Self {
        Self { text, ..self }
    }

    const fn words(self, words: &'static str) -> Self {
        Self { words, ..self }
    }

    const fn under(self, under: &'static str) -> Self {
        Self { under, ..self }
    }

    const fn offered(self) -> Self {
        Self {
            offered: true,
            ..self
        }
    }
}

pub(super) type Group = (&'static str, &'static [Entry]);

pub(super) struct Section {
    pub tab: Tab,
    pub name: &'static str,
    pub groups: &'static [Group],
}

pub(super) const LOGIN: &str = if cfg!(windows) {
    "Start when you sign in to Windows"
} else {
    "Start when you log in"
};
pub(super) const DISLIKED: &str = "Skip songs I've disliked";
pub(super) const THEME_ACCENT: &str = "Use the theme’s accent";
pub(super) const DEVICE_CHANGE: &str = "Keep playing when the output device changes";
pub(super) const AWAKE: &str = "Keep the PC awake while playing on a speaker";

pub(super) static SECTIONS: [Section; 10] = [
    Section {
        tab: Tab::Playback,
        name: "Playback",
        groups: &[
            (
                /* tr */ "What plays",
                &[
                    row("Prefer song versions")
                        .text("Some uploads are music videos with intros or skits in the audio. Play the song version instead when there is one.")
                        .offered(),
                    row("Autoplay similar songs when a list ends")
                        .text("When a playlist, album or other list ends, play on with songs like its last one. Off, the list starts again from the top. Repeat all always starts it again.")
                        .offered(),
                    row("Skip non-music in radio")
                        .text("Radio and autoplay leave out user uploads and podcast episodes. Tracks you pick always play.")
                        .words("filters")
                        .offered(),
                    row("SponsorBlock")
                        .text("Skips the intros and outros SponsorBlock users marked in music videos.")
                        .words("skip non-music parts intros outros")
                        .offered(),
                    row(DISLIKED)
                        .text("Playlists, albums and radio move past songs you've disliked. A song you pick yourself still plays.")
                        .words("filters")
                        .offered(),
                    row("Skip explicit songs")
                        .text("Playlists, albums and radio move past songs YouTube marks explicit, and lists show them dimmed. A song you pick yourself still plays.")
                        .words("filters")
                        .offered(),
                    row("Blocked artists")
                        .text("Their songs are skipped and shown dimmed. Block an artist from a song's menu or the artist's page.")
                        .words("filters unblock")
                        .offered(),
                ],
            ),
            (
                /* tr */ "Between songs",
                &[
                    row("Skip silence")
                        .text("Skips the silence before a song starts and after it ends. Everywhere also shortens silences of 2 seconds or more inside a song.")
                        .offered(),
                    row("Crossfade")
                        .text("The end of a song fades into the next. Songs from the same album play without a fade, and Next and Previous cut.")
                        .words("crossfade gapless transition")
                        .offered(),
                    row("Fade on skip")
                        .text("Next, Previous and a click on another song fade over 2 seconds instead of cutting.")
                        .words("crossfade gapless transition")
                        .under("Crossfade"),
                ],
            ),
            (
                /* tr */ "Speed and volume",
                &[
                    row("Playback speed")
                        .text("Faster or slower, at the same pitch.")
                        .offered(),
                    row("Volume step")
                        .text("How much the mouse wheel and the Up and Down keys change the volume.")
                        .offered(),
                ],
            ),
            (
                /* tr */ "At night",
                &[
                    row("Sleep timer")
                        .text("Adds a Sleep timer button to the player bar, to pause the music after a while.")
                        .offered(),
                    row("Fade out")
                        .text("Before the sleep timer pauses, the music fades out over this long.")
                        .words("sleep timer")
                        .under("Sleep timer"),
                ],
            ),
            (
                /* tr */ "With friends",
                &[row("Listen together")
                    .text("Hear the same song at the same moment as your friends. Start a room, or join one.")
                    .words("rooms name privacy relay")],
            ),
        ],
    },
    Section {
        tab: Tab::Sound,
        name: "Sound",
        groups: &[
            (
                "How it sounds",
                &[
                    row("Match song volumes")
                        .text("Turns louder songs down to the same level, as YouTube Music's own player does.")
                        .words("volume normalization normalisation loudness replaygain")
                        .offered(),
                    row("Even out loudness")
                        .text("Brings quiet parts up and loud parts down, for low volume or a noisy room. Strong flattens a lot.")
                        .words("compressor dynamic range")
                        .offered(),
                    row("Equalizer")
                        .text("Shapes the sound of every song. Custom… lets you set each band.")
                        .words("equalizer eq bass treble 60 hz 250 hz 1 khz 4 khz 12 khz")
                        .offered(),
                    row("Mono")
                        .text("Plays both channels in each ear, for one earbud or hearing on one side. Speakers too.")
                        .words("accessibility")
                        .offered(),
                    row("Balance")
                        .text("Moves the sound toward the left or the right.")
                        .words("accessibility left right")
                        .offered(),
                ],
            ),
            (
                "Where it plays",
                &[
                    row("Streaming quality")
                        .text("High plays Opus, which sounds better than AAC at about the same data use. Standard always plays AAC at 128 kbps. Songs already loaded keep their quality.")
                        .offered(),
                    row("Output device")
                        .text("Your devices, and speakers on your network.")
                        .words("speakers headphones sound card")
                        .offered(),
                    row(DEVICE_CHANGE)
                        .text("If the device goes away or the system default changes, music plays on through the system default instead of pausing. With no device to play on, it pauses.")
                        .words("unplug disconnect bluetooth headphones speakers default device pause")
                        .offered(),
                    row("Find speakers on the network")
                        .text("DLNA speakers and TVs show in Play on. Looks only while the menu is open. Experimental.")
                        .words("dlna tv cast play on")
                        .offered(),
                    row(AWAKE)
                        .text("The music comes from this PC, so sleep would stop it.")
                        .under("Find speakers on the network"),
                ],
            ),
        ],
    },
    Section {
        tab: Tab::Lyrics,
        name: "Lyrics",
        groups: &[
            (
                "Finding lyrics",
                &[
                    row("Show lyrics")
                        .text("The Lyrics button in the bar and beside the song. Off: they're hidden, and no lyrics are looked up.")
                        .offered(),
                    row("Look up synced lyrics on LRCLIB")
                        .text("Lines follow the song. While lyrics are on screen, LRCLIB gets the song's title, artist, album and length. Off: only the lyrics that come with the song, synced for some songs.")
                        .under("Show lyrics"),
                    row("Lyrics timed by the word")
                        .text("Each word lights up as it's sung. While lyrics are on screen, Lyrictified gets the song's title, and Unison (Better Lyrics) its video ID, or for a music video it doesn't know, its title, artist, album and length. Off: neither is asked.")
                        .under("Show lyrics"),
                ],
            ),
            (
                "Translation",
                &[
                    row("Translate")
                        .text("Show a translation under each line. While it's on, the lines on screen go to Google Translate.")
                        .under("Show lyrics"),
                    row("Translation language")
                        .text("The language of the line under each lyric. Same as the app changes with the Language setting.")
                        .under("Translate"),
                    row("Romanize")
                        .text("Lyrics in another script, such as Japanese or Korean, also in Latin letters. Sent to Google Translate too.")
                        .under("Show lyrics"),
                ],
            ),
            (
                "On screen",
                &[
                    row("Text size")
                        .text("The lines beside the song and in the whole window.")
                        .under("Show lyrics"),
                    row("Lyrics glow and depth")
                        .text("Soft glow on the words being sung and a gentle blur on surrounding lines. Hover or scroll to bring them into focus.")
                        .under("Show lyrics"),
                    row("Mini player lyrics")
                        .text("Shows synced lyrics inside the mini player.")
                        .under("Show lyrics"),
                    row("Desktop lyrics")
                        .text("The line being sung, in a small strip that stays on top of other apps. Drag it where you like; lock it to let clicks through.")
                        .words("karaoke overlay floating strip")
                        .under("Show lyrics"),
                    row("Lock desktop lyrics")
                        .text("Clicks go through the strip to what is behind it.")
                        .under("Desktop lyrics"),
                    row("Desktop lyrics size").under("Desktop lyrics"),
                    row("Reset lyrics settings")
                        .text("Every lyrics setting goes back to how it came.")
                        .under("Show lyrics"),
                ],
            ),
        ],
    },
    Section {
        tab: Tab::Scrobbling,
        name: "Scrobbling",
        groups: &[
            (
                /* tr */ "What's sent",
                &[
                    row("Scrobble")
                        .text("Send what you play to Last.fm and ListenBrainz, once you've played half a track or 4 minutes of it.")
                        .offered(),
                    row("Scrobble other media")
                        .text("Also scrobble user uploads and podcasts.")
                        .under("Scrobble"),
                    row("Use alternative titles")
                        .text("Send the video's original title rather than the translated or romanised one shown here.")
                        .under("Scrobble"),
                    row("Use alternative artists")
                        .text("Send the artist from the video's tags, spelled as the label has it, rather than the first artist shown.")
                        .under("Scrobble"),
                ],
            ),
            (
                "Last.fm",
                &[
                    row("Scrobble to Last.fm").words("last fm connect disconnect services"),
                    row("Last.fm API settings")
                        .text("featherplay's own API account is in use; you can use yours instead. Saving signs you out of Last.fm.")
                        .words("api key shared secret"),
                ],
            ),
            (
                "ListenBrainz",
                &[row("Scrobble to ListenBrainz")
                    .words("listenbrainz user token connect disconnect services")],
            ),
            (
                /* tr */ "Kept on this PC",
                &[
                    row("Listening stats")
                        .text("Stats in the sidebar, and play counts on artist and album pages and the song menu. Kept on this PC; nothing is sent. Off: they're hidden, and nothing new is recorded.")
                        .offered(),
                    row("Past listens")
                        .words("import listenbrainz bring in")
                        .under("Listening stats"),
                    row("Clear listening stats")
                        .text("Removes every play kept on this PC. Scrobbles you sent stay where they are."),
                    row("Stats")
                        .text("Your songs, artists and hours.")
                        .under("Listening stats"),
                ],
            ),
        ],
    },
    Section {
        tab: Tab::Discord,
        name: "Discord",
        groups: &[
            (
                "Connection",
                &[
                    row("Discord status")
                        .text("Show \"Listening to\" with the track on your Discord profile.")
                        .offered(),
                    row("Reconnect automatically")
                        .text("When Discord isn't running or restarts, try again while music plays.")
                        .words("discord status")
                        .under("Discord status"),
                    row("Custom app ID")
                        .text("Use your own Discord application ID so your status shows its name. Leave blank for featherplay's default.")
                        .words("discord status"),
                ],
            ),
            (
                PROFILE,
                &[
                    row("Play song button")
                        .text("A button under the activity that opens the song in a browser.")
                        .words("discord status")
                        .under("Discord status"),
                    row("Links")
                        .text("The title opens the song, the artist their page and the cover the album.")
                        .words("discord status")
                        .under("Discord status"),
                    row("Time")
                        .text("What your profile shows of the track's time while it plays.")
                        .words("discord status")
                        .under("Discord status"),
                    row("Status text")
                        .text("What your status says in member lists and DMs.")
                        .words("discord status")
                        .under("Discord status"),
                ],
            ),
            (
                "Clearing",
                &[
                    row("Clear activity")
                        .text("Remove the track from your profile until the next one starts or you resume.")
                        .words("discord status")
                        .under("Discord status"),
                    row("Clear after a pause")
                        .text("Remove the track when paused this long.")
                        .words("discord status")
                        .under("Discord status"),
                    row("Minutes")
                        .text("0 is right away. Up to 1440.")
                        .words("discord status clear after a pause")
                        .under("Clear after a pause"),
                ],
            ),
        ],
    },
    Section {
        tab: Tab::Look,
        name: /* tr */ "Look",
        groups: &[
            (
                /* tr */ "Colours",
                &[
                    row("Appearance")
                        .text(if cfg!(windows) {
                            /* tr */ "System follows Windows' light or dark mode."
                        } else {
                            /* tr */ "System follows your desktop's light or dark mode."
                        })
                        .words("theme dark mode light mode night")
                        .offered(),
                    row("Theme")
                        .text("Every colour in the window. Default and High contrast follow Appearance; the others bring their own light or dark.")
                        .words("palette colour")
                        .offered(),
                    row("Custom themes")
                        .text("Your own themes are files in a folder. They show in the list above.")
                        .words("palette colour theme"),
                    row(THEME_ACCENT)
                        .text("Off, you pick the accent yourself.")
                        .words("accent")
                        .under("Theme"),
                    row("Accent")
                        .text("From the cover takes the colour of the song that's playing, and a plain grey when the art has none.")
                        .words("accent custom colour hue"),
                ],
            ),
            (
                /* tr */ "Size and language",
                &[
                    row("Language")
                        .text(if cfg!(windows) {
                            /* tr */ "System follows Windows' display language when featherplay has it, and English otherwise."
                        } else {
                            /* tr */ "System follows your system's language when featherplay has it, and English otherwise."
                        })
                        .offered(),
                    row("Zoom")
                        .text("Makes everything in featherplay larger or smaller. Ctrl+Shift+= and Ctrl+Shift+− zoom too; Ctrl+Shift+0 resets.")
                        .words("accessibility")
                        .offered(),
                    row("Card size")
                        .text("How large cards are in Library, Search and discographies.")
                        .offered(),
                    row("Show library as a list")
                        .text("Rows instead of cards in Library.")
                        .offered(),
                ],
            ),
            (
                /* tr */ "Easier on the eyes",
                &[
                    row("Reduce motion")
                        .text(if cfg!(windows) {
                            /* tr */ "On keeps short fades and drops movement and scaling. System follows Windows' animation effects."
                        } else {
                            /* tr */ "On keeps short fades and drops movement and scaling. System follows your desktop's animations."
                        })
                        .words("accessibility animation")
                        .offered(),
                    row("High contrast")
                        .text("Black and white with strong edges and a bright focus ring. Light or dark follows Appearance.")
                        .words("accessibility dark light")
                        .offered(),
                ],
            ),
            (
                /* tr */ "Home and player",
                &[
                    row("Shortcuts")
                        .text("Liked songs, your pins and what you play lately, first on Home.")
                        .words("home")
                        .offered(),
                    row("Suggest from what you play")
                        .text("Off: Shortcuts shows Liked songs and your pins only.")
                        .words("home")
                        .under("Shortcuts"),
                    row("Player bar visualizer")
                        .text("Moves along the foot of the player bar while music plays.")
                        .offered(),
                    row("Collapse sidebar")
                        .text("Icons only. Ctrl+B does the same.")
                        .offered(),
                    row("Now playing side panel")
                        .text("Up next opens beside the song.")
                        .offered(),
                ],
            ),
        ],
    },
    Section {
        tab: Tab::Window,
        name: "Window",
        groups: &[
            (
                "Start and close",
                &[
                    row(LOGIN)
                        .text(if cfg!(windows) {
                            /* tr */ "featherplay opens by itself when you sign in. Nothing plays until you press play."
                        } else {
                            /* tr */ "featherplay opens by itself when you log in. Nothing plays until you press play."
                        })
                        .words("startup autostart boot login"),
                    row("Start in the tray")
                        .text("At sign-in there's no window, just the tray icon. Click it for the mini player.")
                        .words("startup autostart boot login sign in tray minimized")
                        .under(LOGIN),
                    row("Show in the app menu")
                        .text("Adds featherplay and its icon to your desktop's apps, and opens featherplay links with it."),
                    row("When I close the window")
                        .text("In the tray, the music keeps going. Quit from the tray icon's menu.")
                        .words("tray minimise minimize background quit")
                        .offered(),
                    row("Turn off the mini player")
                        .text("Clicking the tray icon opens the main window instead. Right-click always shows the menu.")
                        .words("tray"),
                ],
            ),
            (
                "Notifications and hints",
                &[
                    row("Track notifications")
                        .text("Show a notification when the track changes.")
                        .offered(),
                    row("Show tooltips")
                        .text("Names and shortcuts when you rest the pointer on a button.")
                        .offered(),
                    row("Show settings in search suggestions")
                        .text("Matching settings appear below the music results in the search bar.")
                        .offered(),
                ],
            ),
            (
                /* tr */ "Keyboard",
                &[
                    row("Keyboard shortcuts")
                        .text("Play, skip, search and move around without the mouse.")
                        .words("hotkeys keys"),
                    row("Global hotkeys")
                        .text(if cfg!(windows) {
                            /* tr */ "Play, pause and skip from any app. Each key needs Ctrl, Alt, Shift or Win."
                        } else {
                            /* tr */ "Play, pause and skip from any app. Each key needs Ctrl, Alt, Shift or Super."
                        })
                        .offered(),
                    row("Play or pause")
                        .words("global hotkeys")
                        .under("Global hotkeys"),
                    row("Next").words("global hotkeys").under("Global hotkeys"),
                    row("Previous")
                        .words("global hotkeys")
                        .under("Global hotkeys"),
                    row("Quick search from anywhere")
                        .text("Press the shortcut in any app to find a song and play it.")
                        .words("quick search from anywhere launcher hotkey shortcut")
                        .offered(),
                    row("Quick search")
                        .text("The key that opens it.")
                        .words("quick search from anywhere launcher hotkey shortcut")
                        .under("Quick search from anywhere"),
                ],
            ),
            (
                /* tr */ "Drawing",
                &[
                    row("Title bar")
                        .text(if cfg!(windows) {
                            /* tr */ "Integrated puts search, Back and the window buttons in one row. System is the plain bar Windows draws."
                        } else {
                            /* tr */ "Integrated puts search, Back and the window buttons in one row. System is the frame your desktop draws."
                        })
                        .offered(),
                    row("Background")
                        .text("Mica tints the window with your wallpaper, Mica Alt more strongly.")
                        .words("mica mica alt wallpaper solid"),
                    row("Frosted glass")
                        .text("Blur what’s behind the player bar and menus when your graphics card and transparency settings allow it.")
                        .words("blur transparency acrylic")
                        .offered(),
                    row("Draw with")
                        .text("Graphics card scrolls and animates most smoothly. Processor uses less memory.")
                        .words("renderer processor cpu graphics card gpu")
                        .offered(),
                ],
            ),
        ],
    },
    Section {
        tab: Tab::Network,
        name: /* tr */ "Network",
        groups: &[
            (
                "Connection",
                &[
                    row("Look up YouTube directly")
                        .text("Asks a secure DNS service (Google's, or else Cloudflare's) where YouTube's servers are, instead of your network's DNS. Turn on if songs can't play because a DNS service routes YouTube abroad.")
                        .words("dns network unavailable region dns over https")
                        .offered(),
                    row("Proxy")
                        .text("Enter an HTTP, HTTPS or SOCKS address. Leave blank to use the system proxy.")
                        .words("socks socks4 socks5 http https vpn network")
                        .offered(),
                    row("Proxy credentials")
                        .text(if cfg!(windows) {
                            /* tr */ "Optional username and password for this proxy, kept in Windows Credential Manager."
                        } else {
                            /* tr */ "Optional username and password for this proxy, kept in your keyring."
                        })
                        .words("proxy username password")
                        .under("Proxy"),
                ],
            ),
            (
                "Local API",
                &[
                    row("API server")
                        .text("Let stream overlays, Stream Deck and scripts on this PC show what's playing and control playback. Tools made for Pear's API Server work too.")
                        .words("local api server")
                        .offered(),
                    row("Port")
                        .text("26538 is the one Pear Desktop uses, so its tools find featherplay.")
                        .words("local api server"),
                    row("Access token")
                        .text("Apps send it as \"Authorization: Bearer\" and the token. It stays hidden here, so it doesn't show on stream. Regenerate disconnects the apps using the old one.")
                        .words("local api server regenerate")
                        .under("API server"),
                    row("Amuse")
                        .text("Lets Amuse show what's playing. It needs no token: any app on this PC can see it, but no website other than Amuse's.")
                        .words("local api")
                        .offered(),
                ],
            ),
        ],
    },
    Section {
        tab: Tab::Account,
        name: "Account",
        groups: &[(
            /* tr */ "Signing in",
            &[
                row("Music account")
                    .words("sign in sign out switch google channel")
                    .offered(),
                row("Add what I play to my history")
                    .text("While you're signed in, songs you play for more than a few seconds go in your music account's history, as on the web and the phone, so Listen again and your recommendations learn from them.")
                    .offered(),
            ],
        )],
    },
    Section {
        tab: Tab::About,
        name: "About",
        groups: &[
            (
                "featherplay",
                &[
                    row("Updates")
                        .words("about featherplay version check for updates restart to update")
                        .offered(),
                    row("Check for updates")
                        .text("Once a day, and when songs keep failing to play, ask GitHub whether a newer featherplay is out.")
                        .offered(),
                    row("Install updates automatically")
                        .text("Download a newer version in the background, check it, and install it when you press Restart to update.")
                        .under("Check for updates"),
                ],
            ),
            (
                /* tr */ "If something goes wrong",
                &[row("Logs and bug reports")
                    .text("The log folder holds what featherplay noted, with a crash file for each crash. Copy diagnostics puts the versions, which services are on and the last playback errors on the clipboard. Neither names your account.")
                    .words("copy diagnostics open log folder")],
            ),
            (
                /* tr */ "Licences",
                &[row("Licences").words("licence license open source credits")],
            ),
        ],
    },
];

/// The group that starts with the picture of the profile.
pub(super) const PROFILE: &str = "On your profile";

/// These rule a whole section, so that what depends on them stands like any
/// other row instead of close under them.
const RULERS: [&str; 4] = [
    "Show lyrics",
    "Scrobble",
    "Listening stats",
    "Discord status",
];

pub(super) fn section(tab: Tab) -> &'static Section {
    &SECTIONS[tab as usize]
}

pub(super) fn all() -> impl Iterator<Item = (Tab, &'static Entry)> {
    SECTIONS.iter().flat_map(|section| {
        section
            .groups
            .iter()
            .flat_map(|(_, rows)| *rows)
            .map(|entry| (section.tab, entry))
    })
}

pub(super) fn find(name: &str) -> Option<(Tab, &'static Entry)> {
    all().find(|(_, entry)| entry.name == name)
}

impl Entry {
    /// Close under the switch it depends on, in the same group.
    pub(super) fn hangs(&self, group: &[Entry]) -> bool {
        !RULERS.contains(&self.under) && group.iter().any(|e| e.name == self.under)
    }

    pub(super) fn label(&self, s: &State) -> String {
        s.tr(
            if self.name == "Start in the tray" && !crate::desktop::can_hide(s) {
                "Start minimised"
            } else {
                self.name
            },
        )
    }

    /// Whether this PC has such a thing at all.
    pub(super) fn available(&self, s: &State) -> bool {
        match self.name {
            "When I close the window" | "Turn off the mini player" => crate::desktop::can_hide(s),
            "Global hotkeys"
            | "Play or pause"
            | "Next"
            | "Previous"
            | "Quick search from anywhere"
            | "Quick search" => supports(Feature::GlobalHotkeys),
            "Desktop lyrics" | "Lock desktop lyrics" | "Desktop lyrics size" => {
                supports(Feature::DesktopLyrics)
            }
            "Title bar" => supports(Feature::OwnTitleBar),
            "Background" => supports(Feature::Backdrop),
            "Show in the app menu" => super::startup_apps::menu_shown(s),
            "Install updates automatically" => downloads(),
            _ => true,
        }
    }

    /// The setting to turn on first, the outermost of those that are off.
    pub(super) fn blocker(&self, s: &State) -> Option<&'static str> {
        let (_, parent) = find(self.under)?;
        parent
            .blocker(s)
            .or_else(|| (!opens(s, parent.name)).then_some(parent.name))
    }
}

/// Whether what hangs under this setting can be used.
fn opens(s: &State, name: &str) -> bool {
    let p = &s.settings;
    match name {
        "Crossfade" => p.crossfade > 0,
        "Sleep timer" => p.sleep_timer,
        "Find speakers on the network" => p.find_speakers,
        "Show lyrics" => p.lyrics,
        "Translate" => p.lyrics_translation,
        "Desktop lyrics" => p.desktop_lyrics.on,
        "Scrobble" => p.scrobbling,
        "Listening stats" => p.keep_listening_stats,
        "Discord status" => p.discord && super::services::has_discord(s),
        "Clear after a pause" => p.discord_options.clear_on_pause,
        "Theme" => own_colours(p.colour_theme),
        "Shortcuts" => p.shortcuts,
        "Global hotkeys" => p.hotkeys.is_some(),
        "Quick search from anywhere" => p.quick_search,
        "Proxy" => !p.proxy.is_empty(),
        "API server" => p.local_api,
        "Check for updates" => p.check_for_updates,
        LOGIN => super::startup_apps::at_login(s) == Some(true),
        _ => true,
    }
}

/// A theme that brings its own light or dark, and an accent.
pub(super) fn own_colours(theme: ColourTheme) -> bool {
    theme != ColourTheme::Default && !theme.high_contrast()
}

//! What each setting of the table holds.

use featherplay_controller::controller::Change;
use featherplay_store::{
    BarVisualizer, CardSize, CloseAction, Equalizer, Loudness, LyricsSize, ReduceMotion, Settings,
    SkipSilence, StreamingQuality, StripSize,
};

use super::editor::{Field, Keys, default_keys};
use super::form::{End, Form, Row};
use super::table::{AWAKE, DEVICE_CHANGE, DISLIKED, Entry, LOGIN, THEME_ACCENT};
use super::{Open, State, about, playback, save, services, startup_apps, window};
use crate::Page;

const SIZES: [&str; 3] = ["Small", "Medium", "Large"];

pub(super) fn row(f: &Form<'_>, e: &Entry) -> Row {
    let s = f.s;
    let p = &s.settings;
    match e.name {
        "Prefer song versions" => {
            f.toggle(e, |p| p.prefer_song_versions, Change::PreferSongVersions)
        }
        "Autoplay similar songs when a list ends" => f.toggle(e, |p| p.autoplay, Change::Autoplay),
        "Skip non-music in radio" => f.toggle(
            e,
            |p| p.skip_non_music_in_radio,
            Change::SkipNonMusicInRadio,
        ),
        "SponsorBlock" => f.toggle(e, |p| p.sponsorblock, Change::Sponsorblock),
        DISLIKED => f.toggle(e, |p| p.skip_disliked, Change::SkipDisliked),
        "Skip explicit songs" => f.toggle(e, |p| p.skip_explicit, Change::SkipExplicit),
        "Blocked artists" => playback::blocked(f, e),
        "Skip silence" => f.pick(
            e,
            p.skip_silence,
            [
                (SkipSilence::Off, "Off"),
                (SkipSilence::StartAndEnd, "Start and end"),
                (SkipSilence::Everywhere, "Everywhere"),
            ],
            |_, v| Change::SkipSilence(v),
        ),
        "Crossfade" => f.pick(
            e,
            p.crossfade,
            Settings::CROSSFADES
                .into_iter()
                .zip(["Off", "2 s", "5 s", "8 s", "12 s"]),
            |_, v| Change::Crossfade(v),
        ),
        "Fade on skip" => f.toggle(e, |p| p.fade_on_skip, Change::FadeOnSkip),
        "Playback speed" => f.pick(
            e,
            p.playback_speed,
            Settings::SPEEDS
                .into_iter()
                .zip(["0.5×", "0.75×", "1×", "1.25×", "1.5×", "2×"]),
            |_, v| Change::PlaybackSpeed(v),
        ),
        "Volume step" => f.pick(
            e,
            p.volume_step,
            Settings::VOLUME_STEPS
                .into_iter()
                .zip(["1%", "2%", "5%", "10%"]),
            |_, v| Change::VolumeStep(v),
        ),
        "Sleep timer" => f.toggle(e, |p| p.sleep_timer, Change::SleepTimer),
        "Fade out" => f.pick(
            e,
            p.sleep_fade,
            Settings::SLEEP_FADES
                .into_iter()
                .zip(["No fade", "10 s", "20 s", "30 s"]),
            |_, v| Change::SleepFade(v),
        ),
        "Listen together" => go(f, e, /* tr */ "Open", Page::Room),

        "Match song volumes" => f.toggle(e, |p| p.match_volumes, Change::MatchVolumes),
        "Even out loudness" => f.pick(
            e,
            p.loudness,
            [
                (Loudness::Off, "Off"),
                (Loudness::Light, "Light"),
                (Loudness::Strong, "Strong"),
            ],
            |_, v| Change::Loudness(v),
        ),
        "Equalizer" => {
            let row = f.pick(
                e,
                p.equalizer,
                Equalizer::ALL
                    .into_iter()
                    .zip(["Off", "Bass", "Treble", "Vocal", "Custom…"]),
                playback::preset,
            );
            let bands = (p.equalizer == Equalizer::Custom).then(|| playback::bands(f));
            row.under(bands)
        }
        "Mono" => f.toggle(e, |p| p.mono, Change::Mono),
        "Balance" => playback::balance(f, e),
        "Streaming quality" => f.pick(
            e,
            p.streaming_quality,
            [
                (StreamingQuality::High, "High"),
                (StreamingQuality::Standard, "Standard"),
            ],
            |_, v| Change::StreamingQuality(v),
        ),
        "Output device" => playback::output(f, e),
        DEVICE_CHANGE => f.toggle(
            e,
            |p| p.keep_playing_on_output_device_change,
            Change::KeepPlayingOnOutputDeviceChange,
        ),
        "Find speakers on the network" => f.toggle(e, |p| p.find_speakers, Change::FindSpeakers),
        AWAKE => f.toggle(e, |p| p.keep_awake_on_speaker, Change::KeepAwakeOnSpeaker),

        "Show lyrics" => f.toggle(e, |p| p.lyrics, Change::Lyrics),
        "Look up synced lyrics on LRCLIB" => f.toggle(e, |p| p.lyrics_lrclib, Change::LyricsLrclib),
        "Lyrics timed by the word" => f.toggle(e, |p| p.lyrics_word_timed, Change::LyricsWordTimed),
        "Translate" => f.toggle(e, |p| p.lyrics_translation, Change::LyricsTranslation),
        "Translation language" => window::languages(f, e, true),
        "Romanize" => f.toggle(e, |p| p.lyrics_romanization, Change::LyricsRomanization),
        "Text size" => f.pick(
            e,
            p.lyrics_size,
            LyricsSize::ALL.into_iter().zip(SIZES),
            |_, v| Change::LyricsSize(v),
        ),
        "Lyrics glow and depth" => f.toggle(e, |p| p.lyrics_effects, Change::LyricsEffects),
        "Mini player lyrics" => f.toggle(e, |p| p.mini_lyrics, Change::MiniLyrics),
        "Desktop lyrics" => f.switch(e, p.desktop_lyrics.on, |s: &mut State| {
            let mut strip = s.settings.desktop_lyrics.clone();
            strip.on = !strip.on;
            save(s, Change::DesktopLyrics(strip));
        }),
        "Lock desktop lyrics" => f.switch(e, p.desktop_lyrics.locked, |s: &mut State| {
            let mut strip = s.settings.desktop_lyrics.clone();
            strip.locked = !strip.locked;
            save(s, Change::DesktopLyrics(strip));
        }),
        "Desktop lyrics size" => f.pick(
            e,
            p.desktop_lyrics.size,
            StripSize::ALL.into_iter().zip(SIZES),
            |p, v| {
                let mut strip = p.desktop_lyrics.clone();
                strip.size = v;
                Change::DesktopLyrics(strip)
            },
        ),
        "Reset lyrics settings" => services::asked(
            f,
            e,
            Open::ResetLyrics,
            /* tr */ "Reset…",
            /* tr */ "Reset lyrics settings?",
            "Reset",
            reset_lyrics,
        ),

        "Scrobble" => f.toggle(e, |p| p.scrobbling, Change::Scrobbling),
        "Scrobble other media" => {
            f.toggle(e, |p| p.scrobble_other_media, Change::ScrobbleOtherMedia)
        }
        "Use alternative titles" => {
            f.toggle(e, |p| p.alternative_titles, Change::AlternativeTitles)
        }
        "Use alternative artists" => {
            f.toggle(e, |p| p.alternative_artists, Change::AlternativeArtists)
        }
        "Scrobble to Last.fm" => services::lastfm(f, e),
        "Last.fm API settings" => services::lastfm_keys(f, e),
        "Scrobble to ListenBrainz" => services::brainz(f, e),
        "Listening stats" => f.switch(e, p.keep_listening_stats, crate::stats::toggle),
        "Past listens" => services::past(f),
        "Clear listening stats" if crate::stats::busy(s) => f.quiet(&f.tr("Not now")),
        "Clear listening stats" => services::asked(
            f,
            e,
            Open::ClearStats,
            "Clear…",
            "Clear every play kept on this PC? This can't be undone.",
            "Clear",
            crate::stats::clear,
        ),
        "Stats" => go(f, e, /* tr */ "Open", Page::Stats),

        "Discord status" => services::discord(f, e),
        "Custom app ID" => {
            let empty = f.tr("Default (featherplay)");
            Row::new(End::Under, f.value(e, Field::DiscordId, 230., &empty))
                .under(f.wrong_in(Field::DiscordId))
        }
        "Reconnect automatically"
        | "Play song button"
        | "Links"
        | "Time"
        | "Status text"
        | "Clear activity"
        | "Clear after a pause"
        | "Minutes" => services::discord_row(f, e),

        "Appearance" => window::appearance(f, e),
        "Theme" => window::theme(f, e),
        "Custom themes" => window::custom_themes(f),
        THEME_ACCENT => f.toggle(e, |p| p.theme_accent, Change::ThemeAccent),
        "Accent" => window::accent(f, e),
        "Language" => window::languages(f, e, false),
        "Zoom" => window::zoom(f, e),
        "Card size" => f.pick(
            e,
            p.card_size,
            CardSize::ALL
                .into_iter()
                .zip(["Compact", "Standard", "Large"]),
            |_, v| Change::CardSize(v),
        ),
        "Show library as a list" => f.toggle(e, |p| p.library_list_view, Change::LibraryListView),
        "Reduce motion" => f.pick(
            e,
            p.reduce_motion,
            ReduceMotion::ALL.into_iter().zip(["System", "On", "Off"]),
            |_, v| Change::ReduceMotion(v),
        ),
        "High contrast" => window::high_contrast(f, e),
        "Shortcuts" => f.toggle(e, |p| p.shortcuts, Change::Shortcuts),
        "Suggest from what you play" => {
            f.toggle(e, |p| p.shortcut_suggestions, Change::ShortcutSuggestions)
        }
        "Player bar visualizer" => f.pick(
            e,
            p.bar_visualizer,
            BarVisualizer::ALL.into_iter().zip(["Off", "Bars", "Line"]),
            |_, v| Change::BarVisualizer(v),
        ),
        "Collapse sidebar" => f.toggle(e, |p| p.sidebar_collapsed, Change::SidebarCollapsed),
        "Now playing side panel" => window::side_panel(f, e),

        LOGIN => startup_apps::login(f, e),
        "Start in the tray" => {
            let row = f.toggle(e, |p| p.start_in_tray, Change::StartInTray);
            if crate::desktop::can_hide(s) {
                row
            } else {
                row.text(f.tr("Your desktop has no tray, so the window starts minimised."))
            }
        }
        "Show in the app menu" => startup_apps::menu(f, e),
        "When I close the window" => f.pick(
            e,
            p.close_action,
            [
                (CloseAction::Ask, "Ask"),
                (CloseAction::Quit, "Close featherplay"),
                (CloseAction::Tray, "Keep playing in the tray"),
            ],
            |_, v| Change::CloseAction(v),
        ),
        "Turn off the mini player" => f.toggle(
            e,
            |p| p.tray_click_opens_window,
            Change::TrayClickOpensWindow,
        ),
        "Track notifications" => f.toggle(e, |p| p.notifications, Change::Notifications),
        "Show tooltips" => f.toggle(e, |p| p.tooltips, Change::Tooltips),
        "Show settings in search suggestions" => f.toggle(
            e,
            |p| p.settings_in_suggestions,
            Change::SettingsInSuggestions,
        ),
        "Keyboard shortcuts" => f.press(
            "pref-Keyboard shortcuts",
            /* tr */ "Show shortcuts",
            |s: &mut State| s.menus.shortcuts = true,
        ),
        "Global hotkeys" => f.switch(e, p.hotkeys.is_some(), |s: &mut State| {
            s.preferences.stop_hearing();
            let keys = s.settings.hotkeys.is_none().then(default_keys);
            save(s, Change::Hotkeys(keys));
        }),
        "Play or pause" => f.keys(e, Keys::PlayPause),
        "Next" => f.keys(e, Keys::Next),
        "Previous" => f.keys(e, Keys::Previous),
        "Quick search from anywhere" => f.toggle(e, |p| p.quick_search, Change::QuickSearch),
        "Quick search" => f.keys(e, Keys::QuickSearch),
        "Title bar" => window::title_bar(f, e),
        "Background" => window::background(f, e),
        "Frosted glass" => f.toggle(e, |p| p.frosted_glass, Change::FrostedGlass),
        "Draw with" => window::draw_with(f, e),

        "Look up YouTube directly" => services::direct(f, e),
        "Proxy" => {
            let empty = f.tr("System proxy");
            Row::new(End::Under, f.value(e, Field::Proxy, 300., &empty))
                .under(f.wrong_in(Field::Proxy))
        }
        "Proxy credentials" => services::proxy_login(f, e),
        "API server" => services::api(f, e),
        "Port" => {
            Row::new(End::Beside, f.value(e, Field::Port, 92., "")).under(f.wrong_in(Field::Port))
        }
        "Access token" => services::token(f, e),
        "Amuse" => services::amuse(f, e),

        "Music account" => {
            let row = go(
                f,
                e,
                if s.signed_in {
                    /* tr */
                    "Open"
                } else {
                    "Sign in"
                },
                Page::Account,
            );
            row.text(f.tr(if s.signed_in {
                "Your accounts, and signing out."
            } else {
                "Not signed in. Search, radio and everything else already work without an account."
            }))
        }
        "Add what I play to my history" => services::history(f, e),

        "Updates" => about::version(f),
        "Check for updates" => f.toggle(e, |p| p.check_for_updates, Change::CheckForUpdates),
        "Install updates automatically" => {
            f.toggle(e, |p| p.install_updates, Change::InstallUpdates)
        }
        "Logs and bug reports" => about::logs(f),
        _ => Row::default(),
    }
}

fn go(f: &Form<'_>, e: &Entry, label: &'static str, page: Page) -> Row {
    let key = format!("pref-{}", e.name);
    f.press(&key, label, move |s: &mut State| s.navigate(page))
}

/// As they come with the program. Whatever is already so is left alone.
fn reset_lyrics(s: &mut State) {
    let first = Settings::default();
    let p = &s.settings;
    let changes = [
        (p.lyrics != first.lyrics, Change::Lyrics(first.lyrics)),
        (
            p.lyrics_lrclib != first.lyrics_lrclib,
            Change::LyricsLrclib(first.lyrics_lrclib),
        ),
        (
            p.lyrics_word_timed != first.lyrics_word_timed,
            Change::LyricsWordTimed(first.lyrics_word_timed),
        ),
        (
            p.lyrics_translation != first.lyrics_translation,
            Change::LyricsTranslation(first.lyrics_translation),
        ),
        (
            p.lyrics_translation_target != first.lyrics_translation_target,
            Change::LyricsTranslationTarget(first.lyrics_translation_target.clone()),
        ),
        (
            p.lyrics_romanization != first.lyrics_romanization,
            Change::LyricsRomanization(first.lyrics_romanization),
        ),
        (
            p.lyrics_size != first.lyrics_size,
            Change::LyricsSize(first.lyrics_size),
        ),
        (
            p.lyrics_effects != first.lyrics_effects,
            Change::LyricsEffects(first.lyrics_effects),
        ),
        (
            p.mini_lyrics != first.mini_lyrics,
            Change::MiniLyrics(first.mini_lyrics),
        ),
        (
            p.desktop_lyrics != first.desktop_lyrics,
            Change::DesktopLyrics(first.desktop_lyrics.clone()),
        ),
    ];
    for (_, change) in changes.into_iter().filter(|(other, _)| *other) {
        save(s, change);
    }
}

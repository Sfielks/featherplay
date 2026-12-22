use featherplay_controller::controller::{Action, Change};
use featherplay_store::{Equalizer, Loudness, Settings, SkipSilence, StreamingQuality};
use rune::row;

use super::{Form, State, options, save};
use crate::controls;
use crate::ui::{body, button};

pub(super) fn playback(f: &mut Form<'_>) {
    let s = f.s;
    let p = &s.settings;
    f.heading("What plays");
    f.toggle(
        "Prefer song versions",
        |p| p.prefer_song_versions,
        Change::PreferSongVersions,
    );
    f.toggle(
        "Autoplay similar songs when a list ends",
        |p| p.autoplay,
        Change::Autoplay,
    );
    f.toggle(
        "Skip non-music in radio",
        |p| p.skip_non_music_in_radio,
        Change::SkipNonMusicInRadio,
    );
    if !cfg!(feature = "probe") && (f.matches("Skip non-music parts") || f.matches("SponsorBlock"))
    {
        f.toggle("SponsorBlock", |p| p.sponsorblock, Change::Sponsorblock);
    }
    f.toggle(
        "Skip songs I've disliked",
        |p| p.skip_disliked,
        Change::SkipDisliked,
    );
    f.toggle(
        "Skip explicit songs",
        |p| p.skip_explicit,
        Change::SkipExplicit,
    );
    if f.matches("Blocked artists") {
        f.entries
            .push(crate::ui::title(&s.theme, &s.tr("Blocked artists"), 16.));
        if s.filters.artists.is_empty() {
            f.note(&s.tr("None yet. Block an artist from a song's menu or the artist's page."));
        }
        for (i, artist) in s.filters.artists.iter().enumerate().rev() {
            let artist = artist.clone();
            f.entries.push(
                row()
                    .gap(10.)
                    .center_y()
                    .child(
                        body(&s.theme, &artist.name)
                            .grow(1.)
                            .max_lines(0)
                            .wrap_anywhere(),
                    )
                    .child(
                        button(
                            &s.theme,
                            &format!("pref-unblock-{i}"),
                            &s.tr("Unblock"),
                            false,
                        )
                        .label(format!("{}, {}", s.tr("Unblock artist"), artist.name))
                        .on_press(move |s: &mut State| {
                            if s.filters.blocks(&artist) {
                                s.send(Action::BlockArtist(artist.clone(), false));
                            }
                        }),
                    ),
            );
        }
    }
    f.heading("Between songs");
    f.choices(
        "Skip silence",
        p.skip_silence,
        [
            (SkipSilence::Off, "Off"),
            (SkipSilence::StartAndEnd, "Start and end"),
            (SkipSilence::Everywhere, "Everywhere"),
        ],
        |_, v| Change::SkipSilence(v),
    );
    f.choices(
        "Crossfade",
        p.crossfade,
        Settings::CROSSFADES
            .into_iter()
            .zip(["Off", "2 s", "5 s", "8 s", "12 s"]),
        |_, v| Change::Crossfade(v),
    );
    if p.crossfade > 0 {
        f.toggle("Fade on skip", |p| p.fade_on_skip, Change::FadeOnSkip);
    }
    f.finish_group();
    f.toggle("Sleep timer", |p| p.sleep_timer, Change::SleepTimer);
    if p.sleep_timer {
        f.choices(
            "Fade out",
            p.sleep_fade,
            Settings::SLEEP_FADES
                .into_iter()
                .zip(["No fade", "10 s", "20 s", "30 s"]),
            |_, v| Change::SleepFade(v),
        );
    }
    f.heading("Speed and volume");
    f.choices(
        "Playback speed",
        p.playback_speed,
        Settings::SPEEDS
            .into_iter()
            .zip(["0.5×", "0.75×", "1×", "1.25×", "1.5×", "2×"]),
        |_, v| Change::PlaybackSpeed(v),
    );
    f.choices(
        "Volume step",
        p.volume_step,
        Settings::VOLUME_STEPS
            .into_iter()
            .zip(["1%", "2%", "5%", "10%"]),
        |_, v| Change::VolumeStep(v),
    );
    super::services::connection(f);
}

pub(super) fn scan(s: &mut State) {
    if cfg!(feature = "probe") || s.preferences.scanning {
        return;
    }
    s.preferences.scanning = true;
    let post = s.post();
    s.transport.runtime.spawn_blocking(move || {
        let devices = featherplay_audio::output_devices();
        post.send(move |s: &mut State| {
            s.preferences.devices = devices;
            s.preferences.scanning = false;
        });
    });
}

fn output(f: &mut Form<'_>) {
    let s = f.s;
    let t = &s.theme;
    let selected = s.settings.output_device.as_deref();
    let active = controls::active_speaker(s);
    let mut list = options().child(
        button(
            t,
            "pref-default-device",
            &s.tr("System default"),
            active.is_none() && selected.is_none(),
        )
        .on_press(|s: &mut State| controls::pick_device(s, None)),
    );
    for (i, device) in super::devices(s).iter().enumerate() {
        let id = device.id.clone();
        list = list.child(
            button(
                t,
                &format!("pref-device-{i}"),
                &device.name,
                active.is_none() && selected == Some(id.as_str()),
            )
            .help(device.name.clone())
            .on_press(move |s: &mut State| controls::pick_device(s, Some(id.clone()))),
        );
    }
    for (i, speaker) in controls::network_speakers(s).iter().enumerate() {
        let id = speaker.id.clone();
        let label = format!("{} · {}", speaker.name, s.tr("Network speaker"));
        list = list.child(
            button(
                t,
                &format!("pref-speaker-{i}"),
                &label,
                active == Some(id.as_str()),
            )
            .on_press(move |s: &mut State| controls::pick_speaker(s, &id)),
        );
    }
    if s.preferences.scanning {
        list = list.child(body(t, &s.tr("Searching…")));
    } else {
        list =
            list.child(button(t, "pref-devices-refresh", &s.tr("Refresh"), false).on_press(scan));
    }
    f.field("Output device", list, true);
    if active.is_none()
        && let Some(id) = selected
        && !super::devices(s).iter().any(|d| d.id == id)
    {
        f.note(id);
    }
}

fn preset(p: &Settings, value: Equalizer) -> Change {
    let mut bands = p.equalizer_bands;
    // The first edit starts at the audible preset. Later edits keep the custom curve.
    if value == Equalizer::Custom && bands == [0; 5] {
        bands = p.equalizer.bands(bands).unwrap_or_default();
    }
    Change::Equalizer(value, bands)
}

#[derive(Clone, Copy)]
enum Level {
    Band(usize),
    Balance,
}

impl Level {
    fn step(self, p: &Settings, delta: i8) -> Option<Change> {
        let adjust = |n: i8, max: i8| {
            if delta == 0 {
                0
            } else {
                n.saturating_add(delta).clamp(-max, max)
            }
        };
        match self {
            Self::Balance => Some(Change::Balance(adjust(p.balance, Settings::BALANCE_MAX))),
            Self::Band(i) if p.equalizer == Equalizer::Custom => {
                let mut bands = p.equalizer_bands;
                let slot = bands.get_mut(i)?;
                *slot = adjust(*slot, Equalizer::MAX_DB);
                Some(Change::Equalizer(p.equalizer, bands))
            }
            _ => None,
        }
    }

    fn show(self, f: &mut Form<'_>, name: &'static str, value: String) {
        let s = f.s;
        let mut controls = options();
        for (delta, label, action) in [
            (-1, "−", /* tr */ "Decrease"),
            (0, value.as_str(), "Reset"),
            (1, "+", /* tr */ "Increase"),
        ] {
            controls = controls.child(
                button(&s.theme, &format!("pref-{name}-{delta}"), label, false)
                    .label(format!("{} {}, {value}", s.tr(action), s.tr(name)))
                    .help(s.tr(action))
                    .on_press(move |s: &mut State| {
                        if let Some(change) = self.step(&s.settings, delta) {
                            save(s, change);
                        }
                    }),
            );
        }
        f.field(name, controls, false);
    }
}

pub(super) fn sound(f: &mut Form<'_>) {
    let s = f.s;
    let p = &s.settings;
    f.heading("How it sounds");
    f.toggle(
        "Match song volumes",
        |p| p.match_volumes,
        Change::MatchVolumes,
    );
    f.choices(
        "Even out loudness",
        p.loudness,
        [
            (Loudness::Off, "Off"),
            (Loudness::Light, "Light"),
            (Loudness::Strong, "Strong"),
        ],
        |_, v| Change::Loudness(v),
    );
    f.choices(
        "Equalizer",
        p.equalizer,
        Equalizer::ALL
            .into_iter()
            .zip(["Off", "Bass", "Treble", "Vocal", "Custom…"]),
        preset,
    );
    if p.equalizer == Equalizer::Custom {
        for (i, label) in ["60 Hz", "250 Hz", "1 kHz", "4 kHz", "12 kHz"]
            .into_iter()
            .enumerate()
        {
            Level::Band(i).show(f, label, format!("{:+} dB", p.equalizer_bands[i]));
        }
        if f.matches("Equalizer") {
            f.entries.push(options().child(
                button(&s.theme, "pref-reset-eq", &s.tr("Reset"), false).on_press(
                    |s: &mut State| {
                        save(s, Change::Equalizer(Equalizer::Off, [0; 5]));
                    },
                ),
            ));
        }
    }
    f.toggle("Mono", |p| p.mono, Change::Mono);
    Level::Balance.show(
        f,
        "Balance",
        match p.balance.cmp(&0) {
            std::cmp::Ordering::Less => format!("{} {}", s.tr("Left"), p.balance.unsigned_abs()),
            std::cmp::Ordering::Equal => s.tr("Centre"),
            std::cmp::Ordering::Greater => format!("{} {}", s.tr("Right"), p.balance),
        },
    );
    f.heading("Where it plays");
    f.choices(
        "Streaming quality",
        p.streaming_quality,
        [
            (StreamingQuality::High, "High"),
            (StreamingQuality::Standard, "Standard"),
        ],
        |_, v| Change::StreamingQuality(v),
    );
    if !cfg!(feature = "probe") {
        if f.matches("Output device") {
            output(f);
        }
        f.toggle(
            "Keep playing when the output device changes",
            |p| p.keep_playing_on_output_device_change,
            Change::KeepPlayingOnOutputDeviceChange,
        );
        f.toggle(
            "Find speakers on the network",
            |p| p.find_speakers,
            Change::FindSpeakers,
        );
        if p.find_speakers {
            f.toggle(
                "Keep the PC awake while playing on a speaker",
                |p| p.keep_awake_on_speaker,
                Change::KeepAwakeOnSpeaker,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeat_edits_preserve_and_bound_the_custom_curve() {
        let mut p = Settings {
            equalizer: Equalizer::Bass,
            ..Settings::default()
        };
        preset(&p, Equalizer::Custom).apply(&mut p);
        assert_eq!(p.equalizer_bands, [8, 0, 0, 0, 0]);
        for delta in [1, -1] {
            for _ in 0..30 {
                Level::Band(0).step(&p, delta).unwrap().apply(&mut p);
                Level::Balance.step(&p, delta).unwrap().apply(&mut p);
            }
            assert_eq!(p.balance, delta * Settings::BALANCE_MAX);
            assert_eq!(p.equalizer_bands, [delta * Equalizer::MAX_DB, 0, 0, 0, 0]);
        }
        preset(&p, Equalizer::Off).apply(&mut p);
        assert!(Level::Band(0).step(&p, 1).is_none());
        preset(&p, Equalizer::Custom).apply(&mut p);
        assert_eq!(p.equalizer_bands[0], -Equalizer::MAX_DB);
    }
}

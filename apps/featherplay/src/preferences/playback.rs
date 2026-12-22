//! How it sounds and where it plays: the bands, the balance and the devices.

use featherplay_controller::controller::{Action, Change};
use featherplay_core::model::ArtistRef;
use featherplay_core::{tr, trn};
use featherplay_store::{Equalizer, Settings};
use rune::{Align, El, GrowthSpec, Tx, col, el, row};

use super::form::{Answer, End, Form, Row};
use super::table::Entry;
use super::{Open, State, save};
use crate::controls;
use crate::ui::parts::slide::{Kind, Range, Shown, Slid, Slide, slide};
use crate::ui::parts::{self, Inks, Say, choice};
use crate::ui::tokens::Type;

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

#[derive(Clone, PartialEq)]
enum Output {
    Pc(Option<String>),
    Speaker(String),
}

pub(super) fn output(f: &Form<'_>, e: &Entry) -> Row {
    let s = f.s;
    let selected = s.settings.output_device.as_deref();
    let speaker = controls::active_speaker(s);
    let devices = super::devices(s);
    let mut answers = vec![Answer {
        head: Some(f.tr("This PC")),
        ..Answer::new(Output::Pc(None), f.tr("System default"))
    }];
    answers.extend(
        devices
            .iter()
            .map(|d| Answer::new(Output::Pc(Some(d.id.clone())), d.name.clone())),
    );
    let gone = selected.filter(|id| !devices.iter().any(|d| d.id == *id));
    if let Some(id) = gone {
        answers.push(Answer {
            small: f.tr("Not connected"),
            ..Answer::new(Output::Pc(Some(id.to_owned())), id.to_owned())
        });
    }
    for (i, speaker) in controls::network_speakers(s).iter().enumerate() {
        answers.push(Answer {
            head: (i == 0).then(|| f.tr("On your network")),
            ..Answer::new(Output::Speaker(speaker.id.clone()), speaker.name.clone())
        });
    }
    let now = match speaker {
        Some(id) => Output::Speaker(id.to_owned()),
        None => Output::Pc(selected.map(str::to_owned)),
    };
    // A list also when there are three of them: names of devices are long.
    let said = answers
        .iter()
        .find(|a| a.value == now)
        .map_or_else(|| f.tr("System default"), |a| a.label.clone());
    let mut row = f.answers(
        e,
        Some(now),
        Some(said),
        answers,
        |s, output| match output {
            Output::Pc(id) => controls::pick_device(s, id),
            Output::Speaker(id) => controls::pick_speaker(s, &id),
        },
    );
    if s.preferences.scanning {
        row.text = Some(f.tr("Searching…"));
    } else {
        if gone.is_some() && speaker.is_none() {
            row.text = Some(
                f.tr("Not connected now. Playback moves to the system default until it's back."),
            );
        }
        let refresh = f.word("pref-devices-refresh", &f.tr("Refresh"), scan);
        row.controls.insert(0, refresh);
    }
    row
}

pub(super) fn preset(p: &Settings, value: Equalizer) -> Change {
    let mut bands = p.equalizer_bands;
    // The first edit starts at the audible preset. Later edits keep the custom curve.
    if value == Equalizer::Custom && bands == [0; 5] {
        bands = p.equalizer.bands(bands).unwrap_or_default();
    }
    Change::Equalizer(value, bands)
}

/// A setting with nothing in its middle, and as much to either side.
#[derive(Clone, Copy)]
enum Level {
    Band(usize),
    Balance,
}

impl Level {
    fn most(self) -> i8 {
        match self {
            Self::Band(_) => Equalizer::MAX_DB,
            Self::Balance => Settings::BALANCE_MAX,
        }
    }

    fn now(self, p: &Settings) -> i8 {
        match self {
            Self::Band(i) => p.equalizer_bands[i],
            Self::Balance => p.balance,
        }
    }

    fn set(self, p: &Settings, value: i8) -> Option<Change> {
        let value = value.clamp(-self.most(), self.most());
        match self {
            Self::Balance => Some(Change::Balance(value)),
            Self::Band(i) if p.equalizer == Equalizer::Custom => {
                let mut bands = p.equalizer_bands;
                *bands.get_mut(i)? = value;
                Some(Change::Equalizer(p.equalizer, bands))
            }
            _ => None,
        }
    }

    fn at(self, value: i8) -> f32 {
        (f32::from(value) / f32::from(self.most()) + 1.) * 0.5
    }

    /// The nearest step. The middle holds a little.
    fn value(self, at: f32) -> i8 {
        let value = (at * 2. - 1.) * f32::from(self.most());
        if value.abs() < 0.7 {
            0
        } else {
            value.round() as i8
        }
    }

    fn slid(self, s: &mut State, slid: Slid, tx: &mut Tx) {
        let now = self.now(&s.settings);
        let next = match slid {
            Slid::Release(at) => self.value(at),
            Slid::Step(by) => now.saturating_add(by.clamp(-24, 24) as i8),
            Slid::End(true) => self.most(),
            Slid::End(false) => -self.most(),
            Slid::To(at) => {
                // Its number stands beside it, and changes in steps.
                let value = self.value(at).into();
                if s.preferences.slides.said.replace(value) == value {
                    tx.live_only();
                }
                return;
            }
            Slid::Grab | Slid::Cancel => return,
        };
        if next != now
            && let Some(change) = self.set(&s.settings, next)
        {
            save(s, change);
        }
    }

    /// Where it stands, also while it is held.
    fn follow(self, s: &State, slide: &Slide) -> i8 {
        if slide.held() {
            return self.value(slide.at());
        }
        let now = self.now(&s.settings);
        slide.set(self.at(now), &[]);
        now
    }
}

/// The sliders of the page.
#[derive(Default)]
pub(super) struct Slides {
    balance: Slide,
    bands: [Slide; 5],
    pub hue: Slide,
    /// The step that the one in the hand was last drawn at.
    pub said: std::cell::Cell<i32>,
}

const BANDS: [&str; 5] = ["60 Hz", "250 Hz", "1 kHz", "4 kHz", "12 kHz"];

fn band<const I: usize>(f: &Form<'_>) -> El {
    let look = f.look;
    let slider = &f.s.preferences.slides.bands[I];
    let level = Level::Band(I);
    let now = level.follow(f.s, slider);
    let (key, name) = (format!("pref-{}", BANDS[I]), f.tr(BANDS[I]));
    let said = match now {
        0 => "0".to_owned(),
        1.. => format!("+{now}"),
        _ => format!("−{}", now.unsigned_abs()),
    };
    let range = Range {
        now: now.into(),
        end: level.most().into(),
        step: 1.,
        said: &format!("{said} dB"),
    };
    let shown = Shown {
        still: f.still,
        ..Shown::default()
    };
    col()
        .w(44.)
        .gap(4.)
        .items_center()
        .child(parts::say(&said, Type::Button, look.ink))
        .child(slide(
            look,
            Inks::plain(look),
            Kind::Band,
            Say::new(&key, &name),
            124.,
            range,
            slider,
            shown,
            |s: &mut State| &mut s.preferences.slides.bands[I],
            |s: &mut State, slid, tx| Level::Band(I).slid(s, slid, tx),
        ))
        .child(parts::say(&name, Type::Time, look.ink2))
}

pub(super) fn bands(f: &Form<'_>) -> El {
    let side = col()
        .gap(12.)
        .items_start()
        .child(f.note(
            &f.tr("Decibels. Boosts turn the overall level down a little, so nothing distorts."),
        ))
        .child(f.pill("pref-reset-eq", &f.tr("Reset"), |s: &mut State| {
            save(s, Change::Equalizer(Equalizer::Custom, [0; 5]));
        }));
    let all = row()
        .role("group")
        .label(f.tr("Equalizer"))
        .gap(14.)
        .children([
            band::<0>(f),
            band::<1>(f),
            band::<2>(f),
            band::<3>(f),
            band::<4>(f),
        ]);
    if f.col < 500. {
        col().w_full().gap(12.).child(all).child(side)
    } else {
        row()
            .w_full()
            .gap(22.)
            .items_start()
            .child(all)
            .child(side.grow(1.).flex_basis(0.).pt(22.))
    }
}

pub(super) fn balance(f: &Form<'_>, e: &Entry) -> Row {
    let slider = &f.s.preferences.slides.balance;
    let now = Level::Balance.follow(f.s, slider);
    let share = u32::from(now.unsigned_abs()) * 100 / Settings::BALANCE_MAX as u32;
    let said = match now {
        0 => f.tr("Centre"),
        1.. => tr!("{}% right", share),
        _ => tr!("{}% left", share),
    };
    let key = format!("pref-{}", e.name);
    let label = e.label(f.s);
    let range = Range {
        now: now.into(),
        end: Settings::BALANCE_MAX.into(),
        step: 1.,
        said: &said,
    };
    let shown = Shown {
        still: f.still,
        ..Shown::default()
    };
    let slider = slide(
        f.look,
        Inks::plain(f.look),
        Kind::Sides,
        Say::new(&key, &label),
        148.,
        range,
        slider,
        shown,
        |s: &mut State| &mut s.preferences.slides.balance,
        |s: &mut State, slid, tx| Level::Balance.slid(s, slid, tx),
    );
    let word = parts::say(&said, Type::Button, f.look.ink)
        .min_w(62.)
        .align(Align::End);
    Row::new(End::Beside, [word, slider])
}

const ARTIST: f32 = 44.;

pub(super) fn blocked(f: &Form<'_>, e: &Entry) -> Row {
    let artists = &f.s.filters.artists;
    if artists.is_empty() {
        return Row::default()
            .text(f.tr("None yet. Block an artist from a song's menu or the artist's page."));
    }
    let n = artists.len();
    let count = trn!("{n} artist" | "{n} artists" % n);
    let open = f.s.preferences.open == Some(Open::Blocked);
    let (key, label) = (format!("pref-{}", e.name), e.label(f.s));
    let fold = choice::value(f.look, Say::new(&key, &label), &count, open)
        .role("button")
        .on_press(move |s: &mut State| {
            s.preferences.open = (!open).then_some(Open::Blocked);
        });
    let list = open.then(|| {
        // The newest first.
        let nth = |s: &State, i: usize| -> Option<ArtistRef> {
            let all = &s.filters.artists;
            all.len()
                .checked_sub(i + 1)
                .and_then(|i| all.get(i))
                .cloned()
        };
        col()
            .key("pref-blocked")
            .role("list")
            .label(&label)
            .w_full()
            .growth(GrowthSpec::default())
            .virtual_rows(
                n,
                ARTIST,
                move |s: &State, i| {
                    nth(s, i)
                        .map_or_else(String::new, |a| {
                            format!("pref-blocked-{:?}-{}", a.id, a.name)
                        })
                        .into()
                },
                move |s: &State, i| nth(s, i).map_or_else(el, |a| artist(s, a)),
            )
    });
    Row::new(End::Beside, [fold]).under(list)
}

fn artist(s: &State, artist: ArtistRef) -> El {
    let look = &s.look;
    let label = format!("{}, {}", s.tr("Unblock artist"), artist.name);
    let key = format!("pref-unblock-{:?}-{}", artist.id, artist.name);
    let name = s.tr("Unblock");
    row()
        .role("listitem")
        .w_full()
        .h(ARTIST)
        .gap(12.)
        .center_y()
        .child(
            parts::say(&artist.name, Type::Text, look.ink)
                .grow(1.)
                .flex_basis(0.)
                .help_when_truncated(&artist.name),
        )
        .child(
            parts::button::words(Inks::plain(look), look, Say::new(&key, &name), false)
                .label(label)
                .on_press(move |s: &mut State| {
                    if s.filters.blocks(&artist) {
                        s.send(Action::BlockArtist(artist.clone(), false));
                    }
                }),
        )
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
        for by in [1, -1] {
            for _ in 0..30 {
                for level in [Level::Band(0), Level::Balance] {
                    let next = level.now(&p) + by;
                    level.set(&p, next).unwrap().apply(&mut p);
                    let now = level.now(&p);
                    assert_eq!(level.value(level.at(now)), now);
                }
            }
            assert_eq!(p.balance, by * Settings::BALANCE_MAX);
            assert_eq!(p.equalizer_bands, [by * Equalizer::MAX_DB, 0, 0, 0, 0]);
        }
        preset(&p, Equalizer::Off).apply(&mut p);
        assert!(Level::Band(0).set(&p, 1).is_none());
        preset(&p, Equalizer::Custom).apply(&mut p);
        assert_eq!(p.equalizer_bands[0], -Equalizer::MAX_DB);
    }
}

use featherplay_controller::{catalog::Source, controller::Change, task};
use featherplay_core::tr;
use featherplay_lyrics::lrclib::Record;
use featherplay_store::{LyricsPick, LyricsSize};
use rune::{El, Key, KeyEvent, TextEdit, TextStyle, Tx, col, row, text_input};

use super::{Job, change, lookup, online, pick};
use crate::{
    Page, State,
    ui::{Icon, body, button, hit, icon_button, muted, scroll, section},
};

mod demo;

pub(super) fn size_key(s: &mut State, event: &KeyEvent, tx: &Tx) -> bool {
    let m = event.mods;
    if m.shift || m.alt || !(m.cmd || m.ctrl) || (m.logo && !cfg!(target_os = "macos")) {
        return false;
    }
    let larger = match &event.key {
        Key::Command('=' | '+') => true,
        Key::Command('-') => false,
        Key::Text(k) if k == "=" || k == "+" => true,
        Key::Text(k) if k == "-" => false,
        _ => return false,
    };
    if tx.key_repeat()
        || s.lyrics
            .sheet
            .as_ref()
            .is_none_or(|sheet| sheet.plain.is_empty() && s.lyrics.lines().is_empty())
    {
        return true;
    }
    let size = match (s.settings.lyrics_size, larger) {
        (LyricsSize::Medium, true) => LyricsSize::Large,
        (LyricsSize::Medium, false) => LyricsSize::Small,
        (LyricsSize::Small, true) | (LyricsSize::Large, false) => LyricsSize::Medium,
        _ => return true,
    };
    change(s, Change::LyricsSize(size));
    true
}

#[derive(Default)]
pub(super) struct Picker {
    pub open: bool,
    side: bool,
    query: TextEdit,
    revision: u64,
    job: Option<Job>,
    failed: bool,
    matches: Vec<Record>,
}

impl Picker {
    pub fn visible(&self, s: &State) -> bool {
        self.open
            && if self.side {
                crate::queue::side_lyrics(s)
            } else {
                s.page == Page::Lyrics
            }
    }

    pub fn close(&mut self) {
        if self.open {
            *self = Self {
                revision: self.revision.wrapping_add(1),
                ..Self::default()
            };
        }
    }
}

pub(super) fn open(s: &mut State, tx: &mut Tx) {
    let Some(track) = s.current() else { return };
    let title = track.display_title();
    let artist = track.artists.first().map_or("", |a| a.name.as_str());
    s.lyrics.picker.query = TextEdit::new(format!("{title} {artist}").trim().to_owned());
    s.lyrics.picker.side = s.page != Page::Lyrics;
    s.lyrics.picker.open = true;
    tx.focus("lyrics-query", true);
    search(s);
}

pub(super) fn dismiss(s: &mut State, tx: &mut Tx) {
    s.lyrics.picker.close();
    tx.focus("lyrics-choose", true);
}

fn search(s: &mut State) {
    let source = s.source();
    if !s.settings.lyrics_lrclib || !(online(&source) || matches!(&*source, Source::Fixtures(_))) {
        return;
    }
    let Some(track) = s.current().cloned() else {
        return;
    };
    let post = s.post();
    let picker = &mut s.lyrics.picker;
    let query = picker.query.text.trim().to_owned();
    if query.is_empty() || !picker.open {
        return;
    }
    picker.revision = picker.revision.wrapping_add(1);
    let revision = picker.revision;
    picker.failed = false;
    picker.matches.clear();
    picker.job = Some(Job(s.transport.runtime.spawn(async move {
        let records = if let Source::Fixtures(f) = &*source {
            let f = f.clone();
            task::blocking(move || demo::records(&f, &track)).await.ok()
        } else {
            match lookup::LIBRARY.as_ref() {
                Some(client) => client.search_text(&query).await.ok(),
                None => None,
            }
        };
        let failed = records.is_none();
        let matches = records
            .unwrap_or_default()
            .into_iter()
            .filter(|record| record.id.is_some() && record.lyrics().is_some())
            .take(30)
            .collect();
        post.send(move |s: &mut State| {
            let picker = &mut s.lyrics.picker;
            if picker.revision == revision {
                picker.matches = matches;
                picker.failed = failed;
                picker.job = None;
            }
        });
    })));
}

fn choose(s: &mut State, revision: u64, index: usize) {
    let picker = &s.lyrics.picker;
    if picker.revision != revision {
        return;
    }
    let Some(record) = picker.matches.get(index) else {
        return;
    };
    let Some(id) = record.id else { return };
    let selected = LyricsPick::Lrclib {
        id,
        plain: record.plain_lyrics.clone(),
        synced: record.synced_lyrics.clone(),
        lyricsfile: record.lyricsfile.clone(),
    };
    pick(s, Some(selected));
}

fn duration(seconds: u64) -> String {
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

pub(super) fn chooser(s: &State) -> El {
    let t = &s.theme;
    let p = &s.lyrics.picker;
    let sheet = s.lyrics.sheet.as_deref();
    let description = match s.current().and_then(|track| track.duration) {
        Some(d) => tr!(
            "Matches from LRCLIB. This song is {} long. What you pick is kept for this song.",
            duration(d.as_secs())
        ),
        None => s.tr("Matches from LRCLIB. What you pick is kept for this song."),
    };
    let mut dialog = col()
        .key("lyrics-chooser")
        .grow(1.)
        .min_h(0.)
        .gap(10.)
        .padding(8.)
        .child(section(t, &s.tr("Choose other lyrics")))
        .child(muted(t, &description).wrap());
    dialog = dialog.child(
        row()
            .gap(8.)
            .center_y()
            .child(
                text_input(&p.query, TextStyle::new(14., 400.).lh(21.))
                    .key("lyrics-query")
                    .label(s.tr("Search LRCLIB"))
                    .single_line()
                    .grow(1.)
                    .min_w(0.)
                    .h(36.)
                    .px(10.)
                    .py(7.)
                    .radius(8.)
                    .fill(t.panel)
                    .border(1., t.border)
                    .color(t.text)
                    .focus_ring(2., 2., t.accent)
                    .on_edit(|s: &mut State| &mut s.lyrics.picker.query)
                    .on_input_key(|s: &mut State, ev: &KeyEvent, tx: &mut Tx| match ev.key {
                        Key::Enter => {
                            if !tx.key_repeat() {
                                search(s);
                            }
                            true
                        }
                        Key::Escape => super::immersive_key(s, ev, tx),
                        _ => false,
                    }),
            )
            .child(
                icon_button(
                    t,
                    "lyrics-search",
                    &s.tr("Search LRCLIB"),
                    Icon::Search,
                    false,
                )
                .on_press(search),
            ),
    );
    let mut list = scroll("lyrics-matches");
    if p.job.is_some() || p.failed {
        let status = if p.failed {
            "LRCLIB isn't answering. Try again later."
        } else {
            "Finding lyrics…"
        };
        list = list.child(muted(t, &s.tr(status)).wrap());
    } else {
        if let Some(sheet) = sheet.filter(|sheet| sheet.from_song)
            && let Some(track) = s.current()
        {
            let first = sheet
                .lines
                .iter()
                .map(|l| &l.text)
                .chain(&sheet.plain)
                .find(|l| !l.trim().is_empty())
                .map_or("", String::as_str);
            let label = format!("{} · {}", track.display_title(), s.tr("From YouTube Music"));
            list = list
                .child(match_row(s, "lyrics-match-song", &label, first, true).on_press(dismiss));
        } else if p.matches.is_empty() {
            list = list.child(muted(t, &s.tr("No matches on LRCLIB. Try other words.")).wrap());
        }
        let revision = p.revision;
        for (i, record) in p.matches.iter().enumerate() {
            let name = record.track_name.as_deref().unwrap_or_default();
            let artist = record.artist_name.as_deref().unwrap_or_default();
            let kind = s.tr(if record.synced() { "Synced" } else { "Plain" });
            let album = record
                .album_name
                .as_deref()
                .filter(|v| !v.is_empty())
                .map(|v| format!(" · {v}"))
                .unwrap_or_default();
            let length = record
                .duration
                .filter(|d| d.is_finite() && *d > 0.)
                .map(|d| format!(" · {}", duration(d.round() as u64)))
                .unwrap_or_default();
            let label = format!("{name} · {artist}{album}{length} · {kind}");
            let in_use = sheet.is_some_and(|sheet| sheet.record == record.id);
            let item = match_row(
                s,
                &format!("lyrics-match-{i}"),
                &label,
                &record.first_line().unwrap_or_default(),
                in_use,
            );
            list = list.child(item.on_press(move |s: &mut State| choose(s, revision, i)));
        }
    }
    let choice = if sheet.is_some_and(|sheet| sheet.picked) {
        button(
            t,
            "lyrics-auto",
            &s.tr("Back to the automatic match"),
            false,
        )
        .on_press(|s: &mut State| pick(s, None))
    } else {
        button(
            t,
            "lyrics-none",
            &s.tr("None of these: no lyrics for this song"),
            false,
        )
        .on_press(|s: &mut State| pick(s, Some(LyricsPick::None)))
    };
    dialog.child(list).child(
        row()
            .gap(8.)
            .flex_wrap()
            .child(choice)
            .child(button(t, "lyrics-close", &s.tr("Close"), false).on_press(dismiss)),
    )
}

fn match_row(s: &State, key: &str, label: &str, first: &str, in_use: bool) -> El {
    let t = &s.theme;
    let mut item = hit(t, key, label).padding(10.).gap(6.).child(
        col()
            .grow(1.)
            .min_w(0.)
            .gap(3.)
            .child(body(t, label).help_when_truncated(label))
            .child(muted(t, first).help_when_truncated(first)),
    );
    if in_use {
        item = item
            .child(Icon::Check.element(18., t.accent))
            .child(muted(t, &s.tr("In use")))
            .a11y_selected(true);
    }
    item
}

pub(super) fn menu(s: &State) -> El {
    let t = &s.theme;
    let l = &s.lyrics;
    let settings = &s.settings;
    let mut sizes = row().gap(6.).flex_wrap();
    for (size, name) in LyricsSize::ALL
        .into_iter()
        .zip(["Small", "Medium", "Large"])
    {
        sizes = sizes.child(
            button(
                t,
                &format!("lyrics-size-{name}"),
                &s.tr(name),
                settings.lyrics_size == size,
            )
            .on_press(move |s: &mut State| change(s, Change::LyricsSize(size))),
        );
    }
    let mut menu = scroll("lyrics-settings")
        .gap(12.)
        .padding(8.)
        .child(section(t, &s.tr("Text size")))
        .child(sizes);
    if let Some(sheet) = &l.sheet
        && !sheet.tappable().is_empty()
    {
        if sheet.lines.is_empty() && !l.tapped {
            menu = menu.child(muted(
                t,
                &s.tr("These lines were timed for another version"),
            ));
        }
        menu = menu
            .child(super::view::timing_controls(s))
            .child(row().flex_wrap().gap(8.).child(
                button(t, "lyrics-tap", &s.tr("Sync by tapping"), false).on_press(
                    |s: &mut State, tx: &mut Tx| {
                        tx.blur();
                        s.lyrics.menu = false;
                        s.lyrics.karaoke = false;
                        s.lyrics.taps = Some(Vec::new());
                        lookup::decorate(s);
                    },
                ),
            ));
    }
    let mut sources = row().flex_wrap().gap(8.);
    for (id, name, on, edit) in [
        (
            "lyrics-library",
            "Look up synced lyrics on LRCLIB",
            settings.lyrics_lrclib,
            Change::LyricsLrclib as fn(bool) -> Change,
        ),
        (
            "lyrics-words",
            "Lyrics timed by the word",
            settings.lyrics_word_timed,
            Change::LyricsWordTimed,
        ),
        (
            "lyrics-translate",
            "Translate",
            settings.lyrics_translation,
            Change::LyricsTranslation,
        ),
        (
            "lyrics-romanize",
            "Romanize",
            settings.lyrics_romanization,
            Change::LyricsRomanization,
        ),
        (
            "lyrics-effects",
            "Lyrics glow and depth",
            settings.lyrics_effects,
            Change::LyricsEffects,
        ),
    ] {
        if cfg!(feature = "probe") && id != "lyrics-effects" {
            continue;
        }
        sources = sources.child(
            button(t, id, &s.tr(name), on).on_press(move |s: &mut State| change(s, edit(!on))),
        );
    }
    menu = menu.child(section(t, &s.tr("Lyrics"))).child(sources);
    if !cfg!(feature = "probe") {
        menu = menu.child(muted(t, &s.tr("Show a translation under each line. While it's on, the lines on screen go to Google Translate.")).wrap());
    }
    if settings.lyrics_lrclib && l.sheet.is_some() {
        menu = menu
            .child(button(t, "lyrics-choose", &s.tr("Choose other lyrics…"), false).on_press(open));
    }
    let mut mode = row().gap(8.).flex_wrap();
    if super::strip::supported() {
        mode = mode.child(
            button(
                t,
                "lyrics-desktop",
                &s.tr("Desktop lyrics"),
                settings.desktop_lyrics.on,
            )
            .on_press(|s: &mut State| super::edit_desktop(s, |d| d.on = !d.on)),
        );
        if settings.desktop_lyrics.on {
            let lock = if settings.desktop_lyrics.locked {
                "Unlock desktop lyrics"
            } else {
                "Lock desktop lyrics"
            };
            mode = mode.child(
                button(
                    t,
                    "lyrics-lock",
                    &s.tr(lock),
                    settings.desktop_lyrics.locked,
                )
                .on_press(|s: &mut State| super::edit_desktop(s, |d| d.locked = !d.locked)),
            );
        }
    }
    let label = if l.immersive {
        "Exit immersive mode"
    } else {
        "Immersive mode"
    };
    menu.child(
        mode.child(
            button(t, "lyrics-immersive-toggle", &s.tr(label), l.immersive)
                .on_press(super::immersive::toggle),
        ),
    )
}

use std::time::Duration;

use featherplay_controller::task;
use featherplay_core::tr;
use featherplay_lyrics::tap::Timing;
use featherplay_store::LyricsSize;
use rune::{Color, Cx, El, Family, TextStyle, Tx, col, el, row, text};

use super::{
    Act, act, lookup,
    motion::{self, BODY, LIST},
    online, options, press_line_of, reload, tick,
};
use crate::{
    State,
    ui::{
        Icon, Theme, body, button, hit, icon_button, muted, parts::pop::Aimed as _, scroll, title,
    },
};

fn follow(s: &State) -> El {
    icon_button(
        &s.theme,
        "lyrics-follow",
        &s.tr("Synced lyrics"),
        Icon::Lyrics,
        false,
    )
    .on_press(|s: &mut State| s.lyrics.follow.resume())
}

pub(crate) fn side(s: &State, cx: &mut Cx<State>, width: f32) -> El {
    let t = &s.theme;
    let l = &s.lyrics;
    let page = col()
        .key("lyrics-side")
        .w(width)
        .grow(1.)
        .shrink()
        .min_h(0.)
        .gap(6.)
        .padding(6.)
        .radius(10.)
        .fill(t.raised);
    if l.picker.in_side() {
        return page.child(options::chooser(s));
    }
    let page = with_indicator(s, page);
    content(s, cx, page, side_size(s.settings.lyrics_size))
}

fn side_size(size: LyricsSize) -> f32 {
    match size {
        LyricsSize::Small => 17.,
        LyricsSize::Medium => 20.,
        LyricsSize::Large => 24.,
    }
}

fn lyric_font(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
        .family(Family::Named("Manrope"))
        .tracking(-0.02 * size)
}

const BY_LINE: &str =
    /* tr */
    "Word timing is unavailable for these lyrics, so each line lights up as a whole.";

/// Why the lines of this song light up as a whole, when words were asked for.
pub(super) fn by_line(s: &State) -> Option<&'static str> {
    let l = &s.lyrics;
    let whole = l.sheet.as_ref().is_some_and(|sheet| sheet.words.is_empty());
    let found = l.loading.is_none() && !l.lines().is_empty();
    (s.settings.lyrics_word_timed && whole && found).then_some(BY_LINE)
}

// Keep the side card's top row while word providers are pending. A final
// line-only answer should reveal the label without moving the lyrics.
fn with_indicator(s: &State, parent: El) -> El {
    let l = &s.lyrics;
    let Some(sheet) = &l.sheet else { return parent };
    let (label, why) = if l.lines().is_empty() {
        if sheet.plain.is_empty() || sheet.failed {
            return parent;
        }
        ("Not synced", "These lyrics aren't synced to the song.")
    } else if s.settings.lyrics_word_timed && sheet.words.is_empty() {
        ("Timed by line", BY_LINE)
    } else {
        return parent;
    };
    let mut slot = row().key("lyrics-status-slot").center_y().h(36.).px(10.);
    if l.lines().is_empty() || l.loading.is_none() {
        slot = slot.child(
            muted(&s.theme, &s.tr(label))
                .key("lyrics-status")
                .help(s.theme.tooltip(&s.tr(why))),
        );
    }
    parent.child(slot)
}

fn content(s: &State, cx: &mut Cx<State>, mut page: El, size: f32) -> El {
    let t = &s.theme;
    let l = &s.lyrics;
    let Some(sheet) = &l.sheet else {
        return page.child(status(s));
    };
    if sheet.failed {
        let label = if sheet.plain.is_empty() {
            muted(t, &s.tr("Couldn't load lyrics"))
        } else {
            let why =
                s.tr("Synced lyrics are unavailable right now. Showing plain lyrics instead.");
            muted(t, &s.tr("Synced unavailable")).help(why)
        };
        page = page.child(
            row()
                .key("lyrics-error")
                .gap(8.)
                .center_y()
                .child(label.grow(1.).wrap())
                .child(button(t, "lyrics-retry", &s.tr("Try again"), false).on_press(reload)),
        );
    }
    let lines = l.lines();
    if lines.is_empty() && sheet.plain.is_empty() {
        return if sheet.failed {
            page
        } else {
            page.child(status(s))
        };
    }
    let active = l.active(s.position_ms);
    // Clip changes are live. Only reduced motion uses whole-word steps.
    let reduced = cx.is_reduced_motion();
    let sung = reduced.then(|| l.sung(active, s.position_ms));
    l.sweep.sample(Duration::from_millis(s.position_ms));
    let height = if lines.is_empty() {
        0.
    } else {
        cx.layout_size(LIST).map_or(0., |r| r[1])
    };
    let version = (
        l.generation,
        l.extra.revision,
        active,
        sung,
        size.to_bits(),
        (height.to_bits(), reduced),
        (
            act(s) as u8,
            l.tapped,
            l.timing.offset_ms,
            l.timing.speed.to_bits(),
        ),
        lines.is_empty(),
        (s.settings.lyrics_effects, s.settings.tooltips, t.hover_held),
        featherplay_core::i18n::selected(),
        [t.text, t.dim, t.accent, t.hover, t.active],
    );
    let list = if lines.is_empty() {
        scroll(LIST)
    } else {
        // The outer lines dissolve into the panel as they leave the viewport.
        let list = crate::ui::plain_scroll(LIST).scroll_edge_fade(24.);
        motion::track(s, cx, crate::wheel::listen(list, LIST), active)
    };
    let rows = rune::memo(BODY, version, || {
        lyric_rows(s, size, active, height, reduced)
    });
    page = page.child(list.w_full().child(rows));
    let resume = l.follow.paused() && !lines.is_empty();
    let fixed_credit = lines.is_empty() && (!sheet.credit.is_empty() || sheet.by.is_some());
    if fixed_credit || resume {
        let mut footer = row()
            .key("lyrics-footer")
            .w_full()
            .center_y()
            .gap(6.)
            .flex_wrap();
        if resume {
            footer = footer.child(follow(s));
        }
        if fixed_credit {
            footer = credits(s, sheet, footer, t.dim);
        }
        page = page.child(footer);
    }
    page
}

fn lyric_rows(s: &State, size: f32, active: Option<usize>, height: f32, reduced: bool) -> El {
    let l = &s.lyrics;
    let t = &s.theme;
    let lines = l.lines();
    let sheet = l.sheet.as_ref().expect("rows require a loaded song");
    let mut list = col().w_full().gap(4.);
    if lines.is_empty() {
        let size = (size * 0.85).round();
        for (i, value) in sheet.plain.iter().enumerate() {
            let line = text(value.as_str())
                .font(lyric_font(size, 600.).lh(size * 1.5))
                .color(t.text)
                .wrap()
                .min_h(size);
            let extra = [&l.extra.romanized, &l.extra.translated];
            list = list.child(decorated(t, extra, i, line).px(10.));
        }
        return list;
    }
    list = list.pt(24.).pb(height * 0.5).gap(size * 0.18);
    l.follow.prepare(active, reduced);
    for (i, line) in lines.iter().enumerate() {
        let mut item = if line.text.trim().is_empty() {
            el().key(format!("lyric-{i}")).h(size * 0.75)
        } else {
            lyric(s, i, &line.text, size, active, reduced)
        };
        if !reduced {
            item = l.follow.row(item, i, active);
        }
        list = list.child(item);
    }
    // The source is the entry after the last line. Give it the same
    // stagger so it doesn't run into the lines as the song ends.
    if !sheet.credit.is_empty() || sheet.by.is_some() || l.tapped || !l.timing.is_identity() {
        let row = row()
            .key("lyrics-sources")
            .w_full()
            .center_y()
            .gap(6.)
            .flex_wrap();
        let sources = credits(s, sheet, row, t.dim);
        list = list.child(if reduced {
            sources
        } else {
            l.follow.row(sources, lines.len(), active)
        });
    }
    list
}

fn status(s: &State) -> El {
    let t = &s.theme;
    let message = s.tr(status_text(s));
    let Some(sheet) = s
        .lyrics
        .sheet
        .as_ref()
        .filter(|_| s.current().is_some() && s.lyrics.loading.is_none())
    else {
        return col()
            .key("lyrics-wait")
            .grow(1.)
            .center()
            .child(muted(t, &message).wrap());
    };
    let library = s.settings.lyrics_lrclib;
    let why = super::searched(s);
    let mut empty = scroll("lyrics-empty")
        .padding(14.)
        .gap(10.)
        .child(
            row()
                .size(56., 56.)
                .radius(16.)
                .center()
                .fill(t.panel)
                .border(1., t.border)
                .child(Icon::Lyrics.element(26., t.dim)),
        )
        .child(title(t, &message, 20.).wrap())
        .child(body(t, &s.tr(why)).color(t.dim).wrap());
    let mut actions = col().gap(10.);
    if library {
        let label = if sheet.picked {
            "Choose other lyrics…"
        } else {
            "Search LRCLIB yourself"
        };
        actions = actions
            .child(button(t, "lyrics-choose", &s.tr(label), sheet.picked).on_press(options::open));
    }
    if sheet.picked {
        actions = actions.child(
            button(t, "lyrics-auto", &s.tr("Use the automatic match"), !library)
                .on_press(|s: &mut State| super::pick(s, None)),
        );
    }
    if library || sheet.picked {
        empty = empty.child(actions);
    }
    empty
}

pub(super) fn status_text(s: &State) -> &'static str {
    if s.current().is_none() {
        "Play a song to see its lyrics here"
    } else if s.lyrics.loading.is_some() {
        "Finding lyrics…"
    } else if s.lyrics.sheet.as_ref().is_some_and(|sheet| sheet.failed) {
        "Couldn't load lyrics"
    } else if s
        .lyrics
        .sheet
        .as_ref()
        .is_some_and(|sheet| !sheet.plain.is_empty())
    {
        "Lines aren't synced for this song"
    } else {
        "No lyrics for this song"
    }
}

pub(super) fn credits(s: &State, sheet: &lookup::Sheet, mut row: El, ink: Color) -> El {
    if !sheet.credit.is_empty() {
        row = row.child(credit(
            s,
            "lyrics-credit",
            &sheet.credit,
            sheet.url.as_deref(),
            ink,
        ));
    }
    if let Some((name, url)) = &sheet.by {
        row = row.child(credit(
            s,
            "lyrics-curator",
            &tr!(", timed by {}", name),
            url.as_deref(),
            ink,
        ));
    }
    if !s.lyrics.lines().is_empty()
        && let Some(note) = timing_note(
            s.lyrics.timing,
            s.lyrics.tapped,
            !sheet.credit.is_empty() || sheet.by.is_some(),
        )
    {
        row = row.child(
            muted(&s.theme, &note)
                .color(ink)
                .key("lyrics-timing-note")
                .wrap(),
        );
    }
    row
}

// Keep the timing outside the linked part of the source credit.
fn timing_note(timing: Timing, tapped: bool, has_source: bool) -> Option<String> {
    let note = if tapped {
        if !has_source {
            return Some(tr!("Synced by tapping for this song").to_string());
        }
        tr!("synced by tapping for this song").to_string()
    } else {
        let seconds = (timing.offset_ms.unsigned_abs() as f64 / 100.).round() / 10.;
        if seconds == 0. {
            return None;
        }
        if timing.offset_ms > 0 {
            tr!("{} s later for this song", seconds)
        } else {
            tr!("{} s sooner for this song", seconds)
        }
    };
    Some(if has_source {
        format!("· {note}")
    } else {
        note
    })
}

fn credit(s: &State, id: &str, value: &str, url: Option<&str>, ink: Color) -> El {
    let t = &s.theme;
    let label = muted(t, value).color(ink).wrap();
    let Some(url) = url.filter(|_| online(&s.source())) else {
        return label;
    };
    let url = url.to_owned();
    hit(t, id, value)
        .shrink()
        .min_w(0.)
        .padding(5.)
        .child(label)
        .on_press(move |s: &mut State| {
            if !online(&s.source()) {
                return;
            }
            let link = url.clone();
            task::blocking_detached(&s.transport.runtime, move || {
                if let Err(e) = featherplay_platform::open::url(&link) {
                    featherplay_controller::log!("lyrics credit: {e}");
                }
            });
        })
}

fn lyric(
    s: &State,
    index: usize,
    value: &str,
    size: f32,
    active: Option<usize>,
    reduced: bool,
) -> El {
    let t = &s.theme;
    let l = &s.lyrics;
    let current = active == Some(index);
    let mut line = text(value)
        .font(lyric_font(size, 700.).lh(size * 1.4))
        .color(if current { t.text } else { t.dim })
        .wrap();
    if current {
        if s.settings.lyrics_effects {
            line = line.text_shadow(0., 0., 8., t.accent.alpha(0.22));
        }
        if let Some(parts) = l
            .sheet
            .as_ref()
            .and_then(|sheet| sheet.words.get(index))
            .filter(|parts| !parts.is_empty())
        {
            let position = Duration::from_millis(s.position_ms);
            line = l.sweep.highlight(
                line,
                t,
                parts,
                l.timing,
                position,
                (!reduced).then(|| s.wake()),
            );
        }
    }
    let of = l.of;
    let action = match act(s) {
        Act::Tap => Some("Marks this line as starting now"),
        Act::Seek => Some("Plays from this line"),
        Act::Nothing => None,
    };
    let mut group = decorated(t, [&l.extra.romanized, &l.extra.translated], index, line);
    if !reduced {
        group = l
            .follow
            .lift(group, index, active, s.settings.lyrics_effects);
    }
    let key = format!("lyric-{index}");
    let item = match action {
        Some(action) => hit(t, &key, value)
            .help(t.tooltip(&s.tr(action)))
            .on_aimed_press(
                move |s| (of, act(s)),
                move |s: &mut State, _| press_line_of(s, of, index),
            ),
        None => el().key(key).role("text").label(value).radius(8.),
    };
    let mut item = item.w_full().px(10.).py(7.).child(group);
    if current {
        item = item.a11y_selected(true).fill(t.active);
    }
    item
}

pub(super) fn decorated<const N: usize>(
    t: &Theme,
    extra: [&lookup::Rows; N],
    index: usize,
    line: El,
) -> El {
    let mut group = col().grow(1.).min_w(0.).gap(2.).child(line.w_full());
    for rows in extra {
        if let Some(Some(value)) = rows.get(index) {
            group = group.child(body(t, value).w_full().wrap());
        }
    }
    group
}

pub(super) fn timing_label(s: &State) -> String {
    let timing = s.lyrics.timing;
    let first = s
        .lyrics
        .lines()
        .iter()
        .find(|line| !line.text.trim().is_empty())
        .map_or(0., |line| line.start.as_secs_f64());
    let seconds =
        (((timing.speed - 1.) * first + timing.offset_ms as f64 / 1000.) * 10.).round() / 10.;
    let shift = if seconds < 0. {
        tr!("{} s sooner", -seconds)
    } else if seconds > 0. {
        tr!("{} s later", seconds)
    } else {
        s.tr("On time")
    };
    let speed = ((timing.speed - 1.) * 100.).round() as i32;
    if speed == 0 {
        return shift;
    }
    let pace = if speed > 0 {
        tr!("{} % slower", speed)
    } else {
        tr!("{} % faster", -speed)
    };
    format!("{shift} · {pace}")
}

/// Half a second later, or sooner.
pub(super) fn nudge(s: &mut State, by: i64) {
    s.lyrics.nudge(by);
    tick(s);
}

pub(super) fn reset_timing(s: &mut State) {
    if let Some(taps) = &mut s.lyrics.taps {
        taps.clear();
    }
    s.lyrics.set_timing(Timing::default(), false);
    lookup::decorate(s);
    tick(s);
}

/// From now on a press on a line says that it starts.
pub(super) fn tap_along(s: &mut State, tx: &mut Tx) {
    // The cover alone has no lines, and Up next may have their place.
    super::menu::set_look(s, true, false);
    if super::covered(s) {
        s.toggle_queue();
    }
    tx.blur();
    s.lyrics.taps = Some(Vec::new());
    lookup::decorate(s);
}

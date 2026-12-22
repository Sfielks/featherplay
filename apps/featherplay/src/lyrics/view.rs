use std::time::Duration;

use featherplay_controller::task;
use featherplay_core::tr;
use featherplay_lyrics::tap::Timing;
use featherplay_store::LyricsSize;
use rune::{Align, Color, Cx, El, Family, TextStyle, col, el, row, text};

use super::{
    change, lookup,
    motion::{self, BODY, LIST},
    online, options, press_line, reload, tick,
};
use crate::{
    State,
    ui::{Icon, Theme, body, button, hit, icon_button, muted, scroll, title},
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
    if l.picker.open {
        return page.child(options::chooser(s));
    }
    let page = with_indicator(s, page);
    content(s, cx, page, side_size(s.settings.lyrics_size), true)
}

fn side_size(size: LyricsSize) -> f32 {
    match size {
        LyricsSize::Small => 17.,
        LyricsSize::Medium => 20.,
        LyricsSize::Large => 24.,
    }
}

fn full_size(size: LyricsSize, width: f32, height: f32, karaoke: bool) -> f32 {
    if karaoke {
        let scale = match size {
            LyricsSize::Small => 0.86,
            LyricsSize::Medium => 1.,
            LyricsSize::Large => 1.14,
        };
        return (height * 0.056).min(width * 0.034).clamp(36., 84.) * scale;
    }
    if width < 800. {
        return side_size(size) + if width < 560. { 0. } else { 2. };
    }
    match size {
        LyricsSize::Small => 20.,
        LyricsSize::Medium if width < 1200. => 24.,
        LyricsSize::Medium => 26.,
        LyricsSize::Large if width < 1200. => 30.,
        LyricsSize::Large => 32.,
    }
}

fn lyric_font(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
        .family(Family::Named("Manrope"))
        .tracking(-0.02 * size)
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
        (
            "Timed by line",
            "Word timing is unavailable for these lyrics, so each line lights up as a whole.",
        )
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

pub(crate) fn view(s: &State, cx: &mut Cx<State>, width: f32) -> El {
    let t = &s.theme;
    let l = &s.lyrics;
    let page = col()
        .key("lyrics-page")
        .w_full()
        .grow(1.)
        .min_h(0.)
        .min_w(0.)
        .gap(12.)
        .padding(12.);
    if !s.settings.lyrics {
        return page.center().child(
            button(t, "lyrics-enable", &s.tr("Show lyrics"), false).on_press(|s: &mut State| {
                change(s, featherplay_controller::controller::Change::Lyrics(true))
            }),
        );
    }
    let mut bar = row().key("lyrics-header").w_full().gap(10.).center_y();
    if let Some(track) = s.current() {
        if !l.karaoke && width >= 380. {
            let edge = if width >= 820. { 78. } else { 46. };
            bar = bar.child(s.cover(track, edge));
        }
        let artist = track.artists.first().map_or("", |a| a.name.as_str());
        bar = bar.child(
            col()
                .grow(1.)
                .min_w(0.)
                .child(title(
                    t,
                    &track.display_title(),
                    if width >= 820. { 24. } else { 18. },
                ))
                .child(muted(t, artist)),
        );
    } else {
        bar = bar.child(title(t, &s.tr("Lyrics"), 20.).grow(1.));
    }
    if super::controls_visible(s) && !l.picker.open {
        if !l.menu && !l.karaoke {
            bar = with_indicator(s, bar);
        }
        if wants_follow(s) {
            bar = bar.child(follow(s));
        }
        bar = header_controls(s, bar);
    }
    full_content(s, cx, page.child(bar), width)
}

// The stage already has a cover and song caption. Only its lyrics controls
// and list belong in this column. In a short stacked view, let the chooser,
// menu and tap editor use the header's space so actions stay reachable.
pub(crate) fn stage_lines(
    s: &State,
    cx: &mut Cx<State>,
    stage_width: f32,
    [x, y, width, height]: [f32; 4],
) -> (El, bool) {
    let l = &s.lyrics;
    let expanded = stage_width < 800. && (l.menu || l.picker.open || l.taps.is_some());
    let mut page = col()
        .key("lyrics-page")
        .gap(6.)
        .min_h(0.)
        .min_w(0.)
        .instant_changes();
    page = if expanded {
        page.absolute(x, 0.).size(width, y + height)
    } else {
        page.absolute(x, y).size(width, height)
    };
    (full_content(s, cx, page, stage_width), expanded)
}

fn wants_follow(s: &State) -> bool {
    let l = &s.lyrics;
    l.follow.paused() && !l.lines().is_empty() && !l.menu
}

// Keep the song and lyric baselines still as requests complete, new
// decorations arrive, or the listener takes over scrolling.
pub(crate) fn stage_tools(s: &State, available: f32) -> Option<(El, f32)> {
    use featherplay_controller::controller::Change;

    let l = &s.lyrics;
    if !super::showing(s) || l.picker.open || available < 80. {
        return None;
    }
    let mut bar = row().key("lyrics-header").gap(8.).center_y();
    // Immersive and menu take precedence in narrow windows. The same
    // decoration choices are always available inside the menu.
    let mut used = 80.;
    if wants_follow(s) && available >= used + 44. {
        bar = bar.child(
            follow(s)
                .size(36., 36.)
                .radius(18.)
                .fill(s.theme.selected()),
        );
        used += 44.;
    }
    if l.sheet
        .as_ref()
        .is_some_and(|sheet| !sheet.lines.is_empty() || !sheet.plain.is_empty())
        && available >= used + 44.
    {
        let lang = lookup::language(&s.settings.lyrics_translation_target);
        let name = featherplay_core::i18n::languages()
            .iter()
            .find(|l| l.code == lang)
            .map_or("English", |l| l.name);
        let on = s.settings.lyrics_translation;
        let label = tr!("Translate to {}", name);
        bar = bar.child(
            tool(s, "lyrics-translation-toggle", &label, Icon::Translate, on)
                .help(s.theme.tooltip(&s.tr("Show a translation under each line. While it's on, the lines on screen go to Google Translate.")))
                .on_press(move |s: &mut State| change(s, Change::LyricsTranslation(!on))),
        );
        used += 44.;
        if l.non_latin && available >= used + 44. {
            let on = s.settings.lyrics_romanization;
            bar = bar.child(
                tool(
                    s,
                    "lyrics-romanization-toggle",
                    &s.tr("Romanize"),
                    Icon::Romanize,
                    on,
                )
                .on_press(move |s: &mut State| change(s, Change::LyricsRomanization(!on))),
            );
            used += 44.;
        }
    }
    Some((header_controls(s, bar), used))
}

fn tool(s: &State, id: &str, label: &str, icon: Icon, active: bool) -> El {
    let t = &s.theme;
    let base = crate::ui::target(t, id, label).a11y_selected(active);
    crate::ui::face(t, base, 18., 0.96, (t.hover, t.pressed()))
        .size(36., 36.)
        .fill(if active { t.solid } else { t.selected() })
        .help(t.tooltip(label))
        .child(icon.element(18., if active { t.on_solid } else { t.text }))
}

fn full_content(s: &State, cx: &mut Cx<State>, mut page: El, width: f32) -> El {
    let l = &s.lyrics;
    let t = &s.theme;
    if l.picker.open {
        return page.child(options::chooser(s));
    }
    if l.menu {
        return page.child(options::menu(s));
    }
    if l.taps.is_some() {
        page = page
            .child(body(t, &s.tr("Click each line as you hear it start")).key("lyrics-tap-help"))
            .child(timing_controls(s));
    }
    let size = full_size(s.settings.lyrics_size, width, cx.window_height(), l.karaoke);
    content(s, cx, page, size, false)
}

fn header_controls(s: &State, mut bar: El) -> El {
    let l = &s.lyrics;
    let mode = if !l.immersive {
        "Immersive mode"
    } else if l.karaoke {
        "Immersive: Karaoke"
    } else {
        "Immersive: Regular full screen"
    };
    let icon = if l.karaoke {
        Icon::Lyrics
    } else {
        Icon::Immersive
    };
    bar = bar.child(
        tool(s, super::immersive::TRIGGER, &s.tr(mode), icon, l.immersive)
            .has_popup(rune::HasPopup::Menu)
            .expanded(l.modes_open)
            .on_press(super::immersive::open),
    );
    if l.modes_open {
        bar = bar.portal("home-popup", super::immersive::menu(s));
    }
    if l.taps.is_some() {
        bar = bar.child(
            tool(s, "lyrics-tap-done", &s.tr("Done"), Icon::Check, true)
                .on_press(super::finish_taps),
        );
    } else {
        bar = bar.child(
            tool(
                s,
                "lyrics-menu",
                &s.tr(if l.menu { "Close" } else { "Lyrics menu" }),
                if l.menu { Icon::Close } else { Icon::More },
                l.menu,
            )
            .on_press(|s: &mut State| {
                s.lyrics.menu = !s.lyrics.menu;
            }),
        );
    }
    bar
}

fn content(s: &State, cx: &mut Cx<State>, mut page: El, size: f32, side: bool) -> El {
    let t = &s.theme;
    let l = &s.lyrics;
    let Some(sheet) = &l.sheet else {
        return page.child(status(s, side));
    };
    if sheet.failed {
        let label = if sheet.plain.is_empty() {
            muted(t, &s.tr("Couldn't load lyrics"))
        } else {
            let why =
                s.tr("Synced lyrics are unavailable right now. Showing plain lyrics instead.");
            if side {
                muted(t, &s.tr("Synced unavailable")).help(why)
            } else {
                muted(t, &why)
            }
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
            page.child(status(s, side))
        };
    }
    let mut active = l.active(s.position_ms);
    if l.karaoke
        && let Some(i) = active
        && lines[i].text.trim().is_empty()
    {
        // Several blank stamps can describe one break. Keep one stationary
        // cue and leave room for the preview even on a short stage.
        active = Some(
            lines[..i]
                .iter()
                .rposition(|line| !line.text.trim().is_empty())
                .map_or(0, |j| j + 1),
        );
    }
    // Clip changes are live. Only reduced motion uses whole-word steps.
    let reduced = cx.is_reduced_motion();
    let sung = reduced.then(|| l.sung(active, s.position_ms));
    l.sweep.sample(Duration::from_millis(s.position_ms));
    let height = if lines.is_empty() {
        0.
    } else {
        cx.layout_size(LIST).map_or(0., |r| r[1])
    };
    let staged = !side && !l.immersive && !l.karaoke;
    let field = if staged && !t.themed && !t.high_contrast && !lines.is_empty() {
        crate::art::current_field(s).map(|field| field.mean)
    } else {
        None
    };
    let version = (
        l.generation,
        l.extra.revision,
        active,
        sung,
        size.to_bits(),
        l.karaoke,
        (height.to_bits(), reduced, staged, t.high_contrast, field),
        (
            l.taps.is_some(),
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
        // The outer lines dissolve into the artwork as they leave the viewport.
        let list = crate::ui::plain_scroll(LIST).scroll_edge_fade(24.);
        let list = if l.karaoke {
            list.on_wheel(|_: &mut State, _, tx| {
                tx.live_only();
                true
            })
        } else {
            crate::wheel::listen(list, LIST)
        };
        motion::track(s, cx, list, active, side)
    };
    let rows = rune::memo(BODY, version, || {
        let style = LineStyle::new(t, staged, field);
        lyric_rows(s, size, active, height, reduced, style)
    });
    page = page.child(list.w_full().child(rows));
    let resume = side && l.follow.paused() && !lines.is_empty();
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
            footer = credits(s, sheet, footer);
        }
        page = page.child(footer);
    }
    page
}

#[derive(Clone, Copy)]
struct LineStyle {
    staged: bool,
    next: Color,
    past: Color,
}

impl LineStyle {
    fn new(t: &Theme, staged: bool, field: Option<Color>) -> Self {
        let (next, past) = if let Some(mean) = field {
            // The field's OKLab lightness is at most 0.36 on dark and at least
            // 0.87 on light. Opaque inks keep 4.5:1 and 3:1 even at those
            // edges, including the black press overlay on light artwork.
            let [_, a, b, _] = mean.to_oklab();
            let (next, past, tint) = if t.dark {
                (0.845, 0.66, 0.35)
            } else {
                (0.355, 0.455, 0.9)
            };
            let ink = |l| Color::from_oklab_mapped([l, a * tint, b * tint, 1.]);
            (ink(next), ink(past))
        } else if staged && !t.high_contrast {
            (t.dim, t.dim.alpha(0.7))
        } else {
            (t.dim, t.dim)
        };
        Self { staged, next, past }
    }
}

#[test]
fn staged_lines_keep_their_contrast_on_the_cover_field() {
    let check = |theme: &Theme, mean: Color, ground: Color| {
        let style = LineStyle::new(theme, true, Some(mean));
        let bg = ground.luminance() + 0.05;
        for (ink, floor) in [(theme.text, 7.), (style.next, 4.5), (style.past, 3.)] {
            assert_eq!(ink.a, 1.);
            let fg = ink.luminance() + 0.05;
            assert!(fg.max(bg) / fg.min(bg) >= floor, "{ink:?} on {ground:?}");
        }
    };
    for dark in [false, true] {
        let t = Theme::new(&Default::default(), dark);
        // Black art on light, white art on dark. The mean hue may also
        // differ from the patch behind a line on a multicoloured cover.
        let ground = Color::srgb(if dark { 0x3D3D3D } else { 0xD4D4D4 });
        check(&t, ground, ground);
        for degrees in (0..360).step_by(30) {
            let (sin, cos) = (degrees as f32).to_radians().sin_cos();
            let (l, c) = if dark { (0.36, 0.1) } else { (0.87, 0.055) };
            let mean = Color::from_oklab_mapped([l, c * cos, c * sin, 1.]);
            check(&t, mean, ground);
            check(&t, mean, mean);
            if !dark {
                let [r, g, b, _] = mean.premul_srgb(1.);
                let pressed = |v: f32| (v * (1. - t.pressed().a) * 255.).round() as u8;
                check(&t, mean, Color::srgb_u8(pressed(r), pressed(g), pressed(b)));
            }
        }
        let side = LineStyle::new(&t, false, None);
        assert_eq!((side.next, side.past), (t.dim, t.dim));
        let plain = LineStyle::new(&t, true, None);
        assert_eq!((plain.next, plain.past), (t.dim, t.dim.alpha(0.7)));
    }
}

fn lyric_rows(
    s: &State,
    size: f32,
    active: Option<usize>,
    height: f32,
    reduced: bool,
    style: LineStyle,
) -> El {
    let staged = style.staged;
    let l = &s.lyrics;
    let t = &s.theme;
    let lines = l.lines();
    let sheet = l.sheet.as_ref().expect("rows require a loaded song");
    let mut list = col().w_full().gap(4.);
    if lines.is_empty() {
        let size = (size * 0.85).round();
        for (i, value) in sheet.plain.iter().enumerate() {
            list = list.child(
                decorated(
                    t,
                    [&l.extra.romanized, &l.extra.translated],
                    i,
                    text(value.as_str())
                        .font(lyric_font(size, 600.).lh(size * 1.5))
                        .color(t.text)
                        .wrap()
                        .min_h(size),
                )
                .px(if staged { 12. } else { 10. }),
            );
        }
    } else {
        list = if l.karaoke {
            list.pt(height * 0.42).pb(height * 0.6).gap(size * 0.5)
        } else {
            list.pt(24.).pb(height * 0.5).gap(size * 0.18)
        };
        l.follow.prepare(active, reduced);
        let preview = if l.karaoke { l.next_sung(active) } else { None };
        for (i, line) in lines.iter().enumerate() {
            let mut item = if line.text.trim().is_empty() {
                if l.karaoke && i > 0 && lines[i - 1].text.trim().is_empty() {
                    continue;
                }
                let gap = el()
                    .key(format!("lyric-{i}"))
                    .h(size * if staged { 0.6 } else { 0.75 });
                if l.karaoke && active == Some(i) {
                    gap.w_full().center().child(instrumental(s))
                } else {
                    gap
                }
            } else {
                lyric(s, i, &line.text, size, active, reduced, style)
            };
            if l.karaoke {
                item = l.follow.karaoke(item, i, active, preview);
            }
            if !reduced {
                item = l.follow.row(item, i, active);
            }
            list = list.child(item);
        }
        // The source is the entry after the last line. Give it the same
        // stagger so it doesn't run into the lines as the song ends.
        if !l.karaoke
            && (!sheet.credit.is_empty()
                || sheet.by.is_some()
                || l.tapped
                || !l.timing.is_identity())
        {
            let sources = credits(
                s,
                sheet,
                row()
                    .key("lyrics-sources")
                    .w_full()
                    .center_y()
                    .gap(6.)
                    .flex_wrap(),
            );
            list = list.child(if reduced {
                sources
            } else {
                l.follow.row(sources, lines.len(), active)
            });
        }
    }

    list
}

fn instrumental(s: &State) -> El {
    let t = &s.theme;
    let mut dots = row().gap(4.).a11y_hidden();
    for alpha in [0.9, 0.65, 0.42] {
        dots = dots.child(el().size(5., 5.).radius(2.5).fill(t.dim.alpha(alpha)));
    }
    row()
        .key("lyrics-gap")
        .h(20.)
        .px(10.)
        .center_y()
        .gap(8.)
        .radius(10.)
        .fill(t.hover)
        .child(dots)
        .child(crate::ui::line(&s.tr("Instrumental"), 12., 600., t.dim))
}

fn status(s: &State, side: bool) -> El {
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
    let why = if sheet.picked {
        "You chose no lyrics for this song."
    } else {
        super::searched(s)
    };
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
    let mut actions = if side { col() } else { row().flex_wrap() }.gap(10.);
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

fn credits(s: &State, sheet: &lookup::Sheet, mut row: El) -> El {
    if !sheet.credit.is_empty() {
        row = row.child(credit(
            s,
            "lyrics-credit",
            &sheet.credit,
            sheet.url.as_deref(),
        ));
    }
    if let Some((name, url)) = &sheet.by {
        row = row.child(credit(
            s,
            "lyrics-curator",
            &tr!(", timed by {}", name),
            url.as_deref(),
        ));
    }
    if !s.lyrics.lines().is_empty()
        && let Some(note) = timing_note(
            s.lyrics.timing,
            s.lyrics.tapped,
            !sheet.credit.is_empty() || sheet.by.is_some(),
        )
    {
        row = row.child(muted(&s.theme, &note).key("lyrics-timing-note").wrap());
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

fn credit(s: &State, id: &str, value: &str, url: Option<&str>) -> El {
    let t = &s.theme;
    let label = muted(t, value).wrap();
    let Some(url) = url.filter(|_| online(&s.source())) else {
        return label;
    };
    let url = url.to_owned();
    hit(t, id, value)
        .shrink()
        .min_w(0.)
        .padding(5.)
        .child(label.color(t.accent))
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
    style: LineStyle,
) -> El {
    let staged = style.staged;
    let t = &s.theme;
    let l = &s.lyrics;
    let current = active == Some(index);
    let mut line = text(value)
        .font(lyric_font(size, 700.).lh(size * 1.4))
        .color(if current {
            t.text
        } else if active.is_some_and(|i| index < i) {
            style.past
        } else {
            style.next
        })
        .wrap();
    if l.karaoke {
        line = line.align(Align::Center);
    }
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
    let action = if l.taps.is_some() {
        "Marks this line as starting now"
    } else {
        "Plays from this line"
    };
    let generation = l.generation;
    let revision = l.extra.revision;
    let mut group = decorated(t, [&l.extra.romanized, &l.extra.translated], index, line);
    if !reduced {
        group = l
            .follow
            .lift(group, index, active, s.settings.lyrics_effects, l.karaoke);
    }
    let mut item = hit(t, &format!("lyric-{index}"), value)
        .help(t.tooltip(&s.tr(action)))
        .w_full()
        .px(if staged { 12. } else { 10. })
        .py(if staged { size / 6. } else { 7. })
        .child(group)
        .on_press(move |s: &mut State| {
            if s.lyrics.generation == generation && s.lyrics.extra.revision == revision {
                press_line(s, index);
            }
        });
    if current {
        item = item.a11y_selected(true);
        if !staged || t.high_contrast {
            item = item.fill(t.active);
        }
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

fn timing_label(s: &State) -> String {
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

pub(super) fn timing_controls(s: &State) -> El {
    let t = &s.theme;
    let mut controls = row()
        .key("lyrics-timing")
        .gap(8.)
        .center_y()
        .flex_wrap()
        .child(body(t, &timing_label(s)));
    if s.lyrics.taps.is_none() {
        for (dir, id, label, glyph) in [
            (-1, "lyrics-sooner", "Lines half a second sooner", "−"),
            (1, "lyrics-later", "Lines half a second later", "+"),
        ] {
            controls = controls.child(
                hit(t, id, &s.tr(label))
                    .help(t.tooltip(&s.tr(label)))
                    .size(32., 32.)
                    .center()
                    .child(title(t, glyph, 18.))
                    .on_press(move |s: &mut State| {
                        s.lyrics.nudge(dir);
                        tick(s);
                    }),
            );
        }
    }
    controls.child(
        button(t, "lyrics-reset", &s.tr("Reset"), false).on_press(|s: &mut State| {
            if let Some(taps) = &mut s.lyrics.taps {
                taps.clear();
            }
            s.lyrics.set_timing(Timing::default(), false);
            lookup::decorate(s);
            tick(s);
        }),
    )
}

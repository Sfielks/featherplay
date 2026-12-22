//! The cover stays centred as Up next slides and as one-line titles give way
//! to two lines. Reserve the full caption, but let the credits follow the title.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use featherplay_controller::place::Place;
use featherplay_core::model::{AlbumId, AlbumRef, LikeStatus, Track};
use featherplay_core::text::plain;
use rune::{Color, Cx, El, Family, TextStyle, col, el, row};

use super::{artists, dislike_action, like_action};
use crate::ui::{Icon, Theme, face, line, motion, scroll, target, title};
use crate::{State, art, browse, lyrics, menus};

#[derive(Default)]
struct Release {
    year: Option<String>,
    single: bool,
}

#[derive(Default)]
pub(super) struct Releases {
    known: HashMap<AlbumId, Release>,
    order: VecDeque<AlbumId>,
    pending: Option<Lookup>,
}

struct Lookup {
    id: Arc<AlbumId>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Lookup {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Only the release page knows the year and whether a self-titled song is
/// a single. Keep one read in flight and remember misses for this session.
pub(super) fn poll(s: &mut State) {
    if !s.page.is_stage() || lyrics::immersive(s) || !super::visible(s) {
        s.controls.releases.pending = None;
        return;
    }
    let Some(album) = s
        .current()
        .and_then(|t| t.album.as_ref())
        .filter(|a| !a.id.0.is_empty())
    else {
        s.controls.releases.pending = None;
        return;
    };
    let cache = &s.controls.releases;
    if cache.pending.as_ref().is_some_and(|p| *p.id == album.id) {
        return;
    }
    if cache.known.contains_key(&album.id) {
        s.controls.releases.pending = None;
        return;
    }
    let source = s.source();
    if !menus::current(s, &source) {
        s.controls.releases.pending = None;
        return;
    }
    let id = Arc::new(album.id.clone());
    let request = id.clone();
    let post = s.post();
    let task = s.transport.runtime.spawn(async move {
        let release = source
            .album(&request)
            .await
            .map(|a| Release {
                year: a.summary.year,
                single: a.summary.single,
            })
            .unwrap_or_default();
        post.send(move |s| {
            // An aborted task may already have posted its result, even if a
            // new account is now listening to the very same record.
            if !s
                .controls
                .releases
                .pending
                .as_ref()
                .is_some_and(|p| Arc::ptr_eq(&p.id, &request))
            {
                return;
            }
            s.controls.releases.pending = None;
            if !menus::current(s, &source) {
                return;
            }
            let cache = &mut s.controls.releases;
            if cache.order.len() >= 512
                && let Some(old) = cache.order.pop_front()
            {
                cache.known.remove(&old);
            }
            cache.order.push_back((*request).clone());
            cache.known.insert((*request).clone(), release);
        });
    });
    s.controls.releases.pending = Some(Lookup { id, task });
}

/// The round button here and in the mini player.
pub(crate) fn transport_button(t: &Theme, id: &str, label: &str, icon: Icon, active: bool) -> El {
    let bright = active || matches!(icon, Icon::Previous | Icon::Next | Icon::Unlike);
    let ink = if bright { t.text } else { t.dim };
    let glyph = match icon {
        Icon::Unlike => {
            const POP: &[rune::Beat] = &[
                rune::Beat::new(0.).scale(0.8),
                rune::Beat::new(0.24).scale(1.).easing(motion::EASE_OUT),
            ];
            icon.element(20., ink)
                .key("liked-heart")
                .sequence(rune::Sequence::new(POP).release())
        }
        Icon::Dislike if active => {
            static FILLED: rune::Icon = rune::Icon {
                name: "bar-disliked",
                view: 24.,
                body: r#"<path fill="currentColor" d="M7.4 3.55 H16.1 V14.45 H15.9 C15.75 14.55 15.65 14.7 15.55 14.85 L12.85 20 C12.6 20.35 12.3 20.45 12 20.45 C9.9 20.45 8.45 18.3 8.8 16.1 L9.15 14.45 H5.9 C4.2 14.45 3 12.95 3.33 11.2 L4.67 5.7 C5 4.4 6.1 3.55 7.4 3.55 Z M17.1 3.55 H18.6 C19.9 3.55 20.95 4.6 20.95 5.9 V12.1 C20.95 13.4 19.9 14.45 18.6 14.45 H17.1 Z"/>"#,
            };
            rune::icon(&FILLED, 20.).color(ink)
        }
        _ => icon.element(20., ink).group_color(t.text),
    };
    let base = face(
        t,
        target(t, id, label),
        18.,
        0.96,
        (t.hover, t.overlay(0.2, 0.169)),
    )
    .size(36., 36.)
    .help(t.tooltip(label));
    if icon == Icon::Dislike {
        base.a11y_selected(active).child(glyph)
    } else if active {
        base.fill(t.selected()).a11y_selected(true).child(glyph)
    } else {
        base.child(glyph)
    }
}

fn artwork(s: &State, size: f32, visual: f32, radius: f32) -> El {
    let t = &s.theme;
    let radius = radius * size / visual;
    let tile = s
        .playing_cover(s.current(), size)
        .key("now-cover")
        .radius(radius);
    // Scale both shadow casters with the cached tile. Only the spacer and
    // corners need to follow the changing size on every frame.
    let mut art = el()
        .size(size, size)
        .absolute(0., 0.)
        .origin(0., 0.)
        .scale(visual / size);
    if !t.high_contrast {
        let shadow = |inset: f32, offset, blur, color| {
            let edge = size - 2. * inset;
            el().absolute(inset, inset)
                .size(edge, edge)
                .radius(radius.max(20.))
                .fill(t.raised)
                .shadow(offset, blur, color)
        };
        art = art
            .child(shadow(
                1.,
                16.,
                48.,
                Color::BLACK.alpha(if t.dark { 0.6 } else { 0.2 }),
            ))
            .child(shadow(
                24.,
                36.,
                72.,
                t.accent.alpha(if t.dark { 0.33 } else { 0.22 }),
            ));
    }
    let rim = el()
        .absolute(0., 0.)
        .size(size, size)
        .radius(radius)
        .border(1., t.overlay(0.078, 0.102));
    el().key("now-artwork")
        .size(visual, visual)
        .child(art.child(tile.absolute(0., 0.)).child(rim))
}

// Keep the cover's hue in the caption and its buttons. The field caps
// lightness at 0.36 on dark and starts at 0.87 on light.
fn caption_theme(s: &State) -> Theme {
    let mut t = s.theme;
    if !t.themed
        && let Some(field) = art::current_field(s)
    {
        let [_, a, b, _] = field.mean.to_oklab();
        let tint = |light, amount: f32, cap: f32| {
            let k = amount.min(cap / a.hypot(b).max(f32::EPSILON));
            Color::from_oklab_mapped([light, a * k, b * k, 1.])
        };
        if t.dark {
            t.dim = tint(0.76, 0.35, 0.035);
        } else {
            t.text = tint(0.16, 0.6, 0.035);
            t.dim = tint(0.38, 0.9, 0.06);
        }
    }
    t
}

fn actions(s: &State, t: &Theme, track: &Track) -> El {
    let button = |id, label: &'static str, icon, active| {
        transport_button(t, id, &s.tr(label), icon, active)
            .size(40., 40.)
            .radius(20.)
    };
    let disliked = track.like == LikeStatus::Dislike;
    let dislike = button(
        "now-dislike",
        if disliked {
            "Remove dislike"
        } else {
            "Not for me"
        },
        Icon::Dislike,
        disliked,
    );
    let liked = track.like == LikeStatus::Like;
    let like = button(
        "now-like",
        if liked { "Remove like" } else { "Like" },
        if liked { Icon::Unlike } else { Icon::Like },
        false,
    )
    .a11y_selected(liked);
    let menu = button("now-menu", "More", Icon::More, false);
    let source = s.source();
    let id = track.id.clone();
    row()
        .gap(4.)
        .child(dislike_action(s, track, dislike))
        .child(like_action(s, track, like))
        .child(
            menu.on_press(crate::menus::opener::button(move |s: &mut State| {
                if let Some(track) = s.current().filter(|t| t.id == id) {
                    s.open_track_menu(track.clone(), source.clone());
                }
            })),
        )
}

fn credit(s: &State, t: &Theme, name: &str, place: Option<Place>, artist: bool) -> El {
    let (key, size, weight, height, ink) = if artist {
        ("now-artist", 16., 600., 22., t.dim)
    } else {
        ("now-album", 14., 400., 20., t.dim)
    };
    let name = plain(name);
    let label = line(&name, size, weight, ink).help_when_truncated(&*name);
    let Some(place) = place else {
        return label;
    };
    let mut link = target(t, key, &name).h(height).shrink().min_w(0.);
    if !t.hover_held {
        link = motion::row(link.hover_group_pointer()).child(
            el().absolute(0., height - 1.)
                .h(1.)
                .w_full()
                .group_fill(ink),
        );
    }
    let source = s.source();
    link.child(label).on_press(move |s: &mut State| {
        if menus::current(s, &source) {
            browse::open_place(s, place.clone());
        }
    })
}

fn album_line(s: &State, t: &Theme, album: &AlbumRef, song: &str) -> El {
    let release = s.controls.releases.known.get(&album.id);
    let single = album.title == song && release.is_some_and(|r| r.single);
    let mut row = row().w_full().h(20.).center_y();
    let linked = album.title != song || single;
    if linked {
        let place = (!album.id.0.is_empty()).then(|| Place::Album(album.id.clone()));
        let label = single.then(|| s.tr("Single"));
        row = row.child(credit(
            s,
            t,
            label.as_deref().unwrap_or(&album.title),
            place,
            false,
        ));
    }
    if let Some(year) = release
        .and_then(|r| r.year.as_deref())
        .filter(|v| !v.is_empty())
    {
        let prefix = if linked { " · " } else { "" };
        row = row.child(
            line(&format!("{prefix}{}", plain(year)), 14., 400., t.dim)
                .key("now-year")
                .shrink_by(0.)
                .max_w(96.),
        );
    }
    row
}

struct LyricsLayout {
    stack: bool,
    art: [f32; 3],
    text: [f32; 3],
    font: f32,
    lines: [f32; 4],
}

// Coordinates relative to the cover view, which starts 64 or 72 points
// down the window and leaves 24 points clear above the player bar.
fn lyrics_layout(
    s: &State,
    window: f32,
    width: f32,
    height: f32,
    size: f32,
    settled: f32,
) -> LyricsLayout {
    let pad = if window < 520. {
        20.
    } else if window < 720. {
        24.
    } else {
        40.
    };
    let top = if s.settings.system_title_bar { 0. } else { -8. };
    let bottom = height + 24.;
    if settled < 800. {
        let small = settled < 560.;
        let edge = if small { 120. } else { 128. };
        let y = top + 4.;
        let text_x = pad + edge + 20.;
        // Keep the toolbar and a sung line in view even at 150% zoom.
        let lines_y = y + edge + (bottom - y - edge - 108.).clamp(8., 28.);
        return LyricsLayout {
            stack: true,
            art: [pad, y, edge],
            text: [text_x, y, settled - pad - text_x],
            font: if small { 24. } else { 28. },
            lines: [
                pad - 12.,
                lines_y,
                settled - 2. * pad + 24.,
                bottom - lines_y,
            ],
        };
    }

    let panel = crate::scene::PANEL;
    // Reserve two title lines and both credits. Grow the sleeve beyond
    // one fifth of the stage only once the lyrics have 576 points.
    const GAP: f32 = 64.;
    const CAPTION: f32 = 2. * 33. + 4. + 22. + 2. + 20.;
    let room = bottom - top - 3. * 24. - CAPTION;
    let sleeve = |w: f32| {
        room.min(size)
            .min(440.)
            .min(w * 0.32)
            .min((w * 0.2).max(w - 2. * pad - GAP - 576.))
            .max(160.)
    };
    // Wrap text at the destination width throughout the drawer slide.
    // On very wide screens Up next fits in the margin without moving
    // either column.
    let card = ((window - width) / panel).clamp(0., 1.);
    let edge = sleeve(window) + (sleeve(window - panel) - sleeve(window)) * card;
    let lines_w = (settled - 2. * pad - sleeve(settled) - GAP).min(720.);
    let push = (440. + GAP + 720. + 3. * panel - window).clamp(0., panel);
    let x = ((window - push * card - edge - GAP - lines_w) / 2.).max(pad);
    // At 150% zoom on a 600-point window, even the minimum sleeve can
    // push the album link below the player. Tighten the three vertical
    // gaps first, then shrink just the art, keeping both columns readable.
    let gap = ((bottom - top - CAPTION - 160.) / 3.).clamp(8., 24.);
    let visual = edge.min((bottom - top - CAPTION - 3. * gap).max(64.));
    let y = top + gap + (room - visual).max(0.) / 2.;
    LyricsLayout {
        stack: false,
        art: [x, y, visual],
        text: [x, y + visual + gap, sleeve(settled)],
        font: 24.,
        lines: [x + edge + GAP - 12., top, lines_w + 24., bottom - top],
    }
}

pub(crate) fn view(s: &State, cx: &mut Cx<State>, width: f32, height: f32, lyrics_k: f32) -> El {
    const REST: f32 = 16. + 8. + 22. + 20.;
    let track = s.current();
    let t = &caption_theme(s);
    let notice = track.and_then(|_| crate::rooms::sit_out_line(s, cx, t));
    // Leave room for both lines of the guest notice, even after a wrapped
    // title. A long translation at high zoom can still scroll above the bar.
    let extra = if notice.is_some() {
        12. + 18. + 2. + 18.
    } else {
        0.
    };
    let compact = (height - REST - extra - 2. * 44.).min(width - 80.) < 360.;
    let (cover_font, cover_line) = if compact { (24., 33.) } else { (32., 44.) };
    let caption = REST + 2. * cover_line + extra;
    let window = cx.window_size().0;
    let (size, visual) = crate::scene::cover(s, window, (height - caption).max(160.));
    let settled = crate::scene::layout_width(s, window);
    let target = lyrics_layout(s, window, width, height, size, settled);
    let showing = lyrics::showing(s);
    let scrollable = lyrics_k == 0. && (notice.is_some() || visual + caption > height);
    let mut page = if scrollable {
        scroll("now-playing-page")
    } else {
        col().key("now-playing-page").grow(1.).min_h(0.)
    }
    .w_full();
    // The drawer can reclaim the list as soon as the full view closes.
    // Never mount two sets of lines with the same keys and follow state.
    if showing || (lyrics_k > 0. && !crate::queue::side_lyrics(s)) {
        let (lines, expanded) = lyrics::stage_lines(s, cx, settled, target.lines);
        let reveal = (2. * lyrics_k - 1.).max(0.);
        let lines = if showing && reveal > 0. {
            lines
        } else {
            lines.inert()
        };
        page = page.child(lines.layer_opacity(reveal));
        if expanded {
            return page;
        }
    }

    let mix = |from: f32, to: f32| from + (to - from) * lyrics_k;
    let [x, y, edge] = target.art;
    let [text_x, text_y, text_w] = target.text;
    let left = (width - visual) / 2.;
    let top = ((height - visual - caption) / 2.).max(0.);
    let radius = mix(20., if target.stack { 10. } else { 16. });
    let cover = artwork(s, size, mix(visual, edge), radius).absolute(mix(left, x), mix(top, y));
    let font = mix(cover_font, target.font);
    let line_h = font * 1.375;
    let caption_w = mix(visual, text_w);
    let name = track.map_or_else(|| s.tr("Nothing playing").into(), Track::display_title);
    let style = TextStyle::new(font, 700.)
        .family(Family::Named("Manrope"))
        .lh(line_h)
        .tracking(-0.02 * font);
    // Three 40 px actions, 4 px gaps, 8 px overhang and 12 px of air.
    let buttons_x = visual + 8. - (3. * 40. + 2. * 4.);
    let cover_w = if track.is_some() {
        buttons_x - 12.
    } else {
        visual
    };
    let full_lines = if target.stack { 1 } else { 2 };
    let label = |width, lines| {
        title(t, &name, font)
            .font(style)
            .color(if track.is_some() { t.text } else { t.dim })
            .w(width)
            .max_lines(lines)
    };
    let mut heading = row().w_full();
    if lyrics_k > 0. && lyrics_k < 1. {
        // Crossfade the two wraps, keeping the credits moving continuously
        // when a two-line title becomes a single line beside the sleeve.
        let advance = rune::text::measure(&plain(&name), &[], style, None).0;
        let cover_h = if advance > cover_w {
            line_h * 2.
        } else {
            line_h
        };
        let full_h = if !target.stack && advance > text_w {
            line_h * 2.
        } else {
            line_h
        };
        heading = heading
            .h(mix(cover_h, full_h))
            .child(
                label(cover_w, 2)
                    .key("now-title")
                    .absolute(0., 0.)
                    .opacity(1. - lyrics_k),
            )
            .child(
                label(text_w, full_lines)
                    .absolute(0., 0.)
                    .a11y_hidden()
                    .opacity(lyrics_k),
            );
    } else {
        let text = if lyrics_k == 0. {
            label(cover_w, 2)
        } else {
            label(text_w, full_lines)
        };
        heading = heading.child(text.key("now-title").help_when_truncated(&*name));
    }
    if let Some(track) = track
        && (target.stack || lyrics_k < 1.)
    {
        let mut buttons = actions(s, t, track);
        if target.stack {
            buttons = buttons.absolute(
                mix(buttons_x, -10.),
                mix((cover_line - 40.) / 2., edge - 40.),
            );
        } else {
            buttons = buttons
                .absolute(buttons_x, (line_h - 40.) / 2.)
                .layer_opacity(1. - lyrics_k);
            if showing {
                buttons = buttons.inert();
            }
        }
        heading = heading.child(buttons);
    }
    let mut block = col().w(caption_w).child(heading);
    if let Some(track) = track {
        let by = artists(track);
        let mut artist = row().w_full().h(22.).center_y();
        if !by.is_empty() {
            let place = track
                .artists
                .iter()
                .find_map(|a| a.id.clone())
                .map(Place::Artist);
            artist = artist.child(credit(s, t, &by, place, true));
        }
        block = block.child(el().h(mix(8., 4.))).child(artist);
        if let Some(album) = &track.album
            && !album.title.is_empty()
        {
            block = block
                .child(el().h(2. * lyrics_k))
                .child(album_line(s, t, album, &name));
        }
    }
    if let Some(notice) = notice {
        block = block.child(notice);
    }
    let text_x = mix(left, text_x);
    let text_y = mix(top + visual + 16., text_y);
    if scrollable {
        page.child(
            col()
                .w_full()
                .min_h(visual + caption)
                .pt(text_y)
                .pl(text_x)
                .child(cover)
                .child(block),
        )
    } else {
        page.child(cover).child(block.absolute(text_x, text_y))
    }
}

#[cfg(all(test, feature = "probe"))]
mod tests {
    use super::*;
    use rune::{Env, tooling::HeadlessScopeGuard};
    use std::time::{Duration, Instant};

    #[test]
    fn lyrics_stack_then_share_the_stage_with_the_cover_beside_up_next() {
        let _scope = HeadlessScopeGuard::enter();
        let mut state = crate::probe::start("still-lyrics", true).unwrap();
        state.settings.system_title_bar = false;
        state.settings.nowplaying_side_open = true;
        let mut rt = crate::shell::app(state).headless_runtime((1100., 760.), Env::new(true, 1.));
        rt.frame(0.);
        assert_eq!(
            rt.presented("now-artwork").unwrap().0,
            [40., 60., 128., 128.]
        );
        assert_eq!(
            rt.presented("lyrics-page").unwrap().0,
            [28., 216., 644., 460.]
        );
        assert!(rt.find("now-menu").is_some());
        let [x, y, w, h] = rt.presented("lyrics-menu").unwrap().0;
        assert_eq!([y, w, h], [6., 36., 36.]);
        assert!((rt.presented("now-lyrics").unwrap().0[0] - x - w - 12.).abs() < 0.1);
        rt.click("lyrics-menu");
        assert!(rt.find("now-artwork").is_none());
        rt.click("lyrics-menu");

        rt.set_viewport((1568., 882.), 1.);
        rt.frame(0.);
        rt.frame(0.6);
        let [left, _, edge, _] = rt.presented("now-artwork").unwrap().0;
        let [lines, _, width, _] = rt.presented("lyrics-page").unwrap().0;
        assert!((left - 40.).abs() < 1.);
        assert!((edge - 373.76).abs() < 1.);
        assert!((lines + 12. - left - edge - 64.).abs() < 1.);
        assert!((width - 674.24).abs() < 1.);
        assert!(rt.find("now-menu").is_none());

        rt.set_viewport((2560., 1440.), 1.);
        rt.frame(0.);
        rt.frame(0.6);
        let [left, _, edge, _] = rt.presented("now-artwork").unwrap().0;
        let [lines, _, width, _] = rt.presented("lyrics-page").unwrap().0;
        assert_eq!([left, edge, lines, width], [668., 440., 1160., 744.]);

        // A wide, 600-point-tall window at 150% zoom. Both credits must
        // still be reachable after a title has wrapped to two lines.
        rt.update(|s, _| {
            let current = s.player.as_mut().unwrap().current.as_mut().unwrap();
            current.title = "An unusually long track title ".repeat(5);
        });
        rt.set_viewport((1200., 400.), 1.);
        rt.frame(0.);
        rt.frame(0.6);
        let [_, y, _, h] = rt.presented("now-album").unwrap().0;
        assert!(h > 0. && y + h <= 400. - 84.);
        assert!(rt.presented("now-artwork").unwrap().0[2] < 160.);
    }

    #[test]
    fn wrapped_title_moves_the_credits_but_keeps_cover_and_actions_in_place() {
        let _scope = HeadlessScopeGuard::enter();
        let mut state = crate::probe::start("now-playing", true).unwrap();
        state.settings.system_title_bar = false;
        state.settings.nowplaying_side_open = true;
        let mut rt = crate::shell::app(state).headless_runtime((1100., 760.), Env::new(true, 1.));
        rt.frame(0.);
        let cover = rt.presented("now-cover").unwrap().0;
        let menu = rt.presented("now-menu").unwrap().0;
        assert_eq!(cover, [133., 64., 434., 434.]);
        assert_eq!(menu, [535., 516., 40., 40.]);
        rt.update(|s, _| {
            let current = s.player.as_mut().unwrap().current.as_mut().unwrap();
            current.title = "An unusually long track title ".repeat(5);
        });
        rt.frame(0.);
        assert_eq!(rt.presented("now-cover").unwrap().0, cover);
        assert_eq!(rt.presented("now-menu").unwrap().0, menu);
        let [x, y, _, h] = rt.presented("now-album").unwrap().0;
        assert_eq!([x, y, h], [133., 632., 20.]);
    }

    #[test]
    fn release_lookup_is_shared_until_the_account_changes() {
        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("now-playing", true).unwrap();
        let id = s.current().unwrap().album.as_ref().unwrap().id.clone();
        poll(&mut s);
        let pending = s.controls.releases.pending.as_ref().unwrap().id.clone();
        poll(&mut s);
        assert!(Arc::ptr_eq(
            &pending,
            &s.controls.releases.pending.as_ref().unwrap().id
        ));
        let deadline = Instant::now() + Duration::from_secs(10);
        while s.controls.releases.pending.is_some() {
            assert!(Instant::now() < deadline, "waiting for demo album");
            std::thread::park_timeout(Duration::from_millis(2));
            s.drain();
        }
        poll(&mut s);
        assert!(s.controls.releases.pending.is_none());
        assert_eq!(s.controls.releases.known[&id].year.as_deref(), Some("2014"));
        super::super::event(
            &mut s,
            &featherplay_controller::controller::UiEvent::Unreachable,
        );
        assert!(s.controls.releases.known.is_empty());
        s.show(crate::Page::Home);
        poll(&mut s);
        assert!(s.controls.releases.pending.is_none());
    }
}

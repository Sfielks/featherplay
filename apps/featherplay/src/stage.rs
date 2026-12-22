//! The song on the whole window: the cover or the lyrics, with Up next as a
//! card beside them, or as a sheet in a narrow window. `scene` decides when
//! each is there and how far on its way. With both open the docked Up next and
//! the card are one panel, whose background changes shape. The list in it only
//! changes size where the change begins.

use rune::shape::rounded_rect_points;
use rune::{Color, Cx, El, LineCap, Tx, canvas_live, col, el};

use crate::scene::{At, Frame, PANEL, Song, seen};
use crate::ui::motion::Motion;
use crate::ui::size::FADE;
use crate::{State, chrome, controls, queue};

const INSET: f32 = 10.;
const SHEET_TOP: f32 = 72.;
/// The corners of Up next as a card.
const RADIUS: f32 = 20.;

/// Its light, its header and the cover or the lyrics.
pub(crate) fn song(
    s: &State,
    cx: &mut Cx<State>,
    f: &Frame,
    (header, note): (El, Option<El>),
) -> Song {
    let (w, h) = cx.window_size();
    let own_bar = !s.settings.system_title_bar;
    let foot = f.layout.class.foot();
    let (cover_x, cover_y) = controls::cover_middle((w, h));
    let end = w - PANEL * f.end().card;
    let mut field = col()
        .key("now-light")
        .absolute(0., 0.)
        .size(w, h)
        .fill(s.theme.bg);
    if !s.theme.high_contrast {
        if let Some(cover) = crate::art::current_field(s) {
            field = field.clip_rounded(0.).child(cover.background(w, h));
            if s.theme.themed {
                field = field.child(
                    el().absolute(0., 0.)
                        .size(w, h)
                        .fill(s.theme.bg.alpha(0.45)),
                );
            }
        } else if let Some(rgb) = crate::art::accent(s) {
            let glow = s
                .theme
                .bg
                .mix(Color::srgb(rgb), if s.theme.dark { 0.23 } else { 0.16 });
            field = field.gradient(s.theme.bg, glow);
        }
    }
    // The light only opens. What stands in it grows too, pivoting on the
    // centre of the bar's cover.
    let from = 0.04;
    #[cfg(all(test, feature = "probe"))]
    let from = crate::probe::glass::travel().unwrap_or(from);
    let stage = col()
        .key("now-stage")
        .absolute(0., 0.)
        .size(w, h)
        .origin(cover_x / w, cover_y / h)
        .live_scale(&f.follow(move |at| 1. - from * (1. - at.rise)))
        .child(el().h(chrome::HEIGHT))
        .child(
            col()
                .w(end)
                .grow(1.)
                .min_h(0.)
                .pt(if own_bar { 16. } else { 24. })
                .pb(24.)
                .child(controls::now_playing(
                    s,
                    cx,
                    f,
                    h - foot - (if own_bar { 64. } else { 72. }) - 24.,
                )),
        )
        .child(el().h(foot))
        .children(note);
    Song {
        light: field,
        head: Some(header.absolute(0., 0.)),
        room: stage,
    }
}

/// What Up next stands on beside the page or the song.
#[derive(Clone, Copy, PartialEq)]
enum Panel {
    Dock,
    /// From one to the other with the song.
    Turning,
    Card,
}

/// Up next docked beside the library, and as the song's card. One panel is
/// both when the two are open.
pub(crate) fn panels(
    s: &State,
    cx: &mut Cx<State>,
    f: &Frame,
    transparent: bool,
) -> (Option<El>, Option<El>) {
    let (side, card, rise) = (f.side(), f.card(), f.rise());
    let there = |m: Motion| m.open() || m.moving();
    if f.layout.compact {
        return (None, None);
    }
    if there(side) && there(card) && f.song_shown() {
        let kind = if rise.moving() || rise.value() < 1. {
            Panel::Turning
        } else {
            Panel::Card
        };
        let away = |at: &At| PANEL * (1. - at.side - (at.card - at.side) * at.rise);
        return (None, Some(panel(s, cx, f, kind, away, transparent)));
    }
    // A covered list would mount the same rows as the card a second time.
    let dock = (there(side) && !f.covered()).then(|| {
        let away = |at: &At| PANEL * (1. - at.side);
        panel(s, cx, f, Panel::Dock, away, transparent)
    });
    let stays = f.leads();
    let card = (f.song_shown() && there(card)).then(|| {
        // It sets off about 40 ms behind the cover.
        let arrival = |at: &At| ((at.rise - 0.2) / 0.8).max(0.);
        let away = move |at: &At| PANEL * (1. - at.card) + 24. * (1. - arrival(at));
        panel(s, cx, f, Panel::Card, away, transparent)
            .key("queue-card")
            .live_opacity(&f.follow(move |at| seen(arrival(at), stays)))
    });
    (dock, card)
}

/// It is laid out where it comes to rest. `away` says how far it is from there.
fn panel(
    s: &State,
    cx: &mut Cx<State>,
    f: &Frame,
    kind: Panel,
    away: impl Fn(&At) -> f32 + Copy + 'static,
    transparent: bool,
) -> El {
    let (w, h) = cx.window_size();
    let own_bar = !s.settings.system_title_bar;
    let card_top = if own_bar { chrome::HEIGHT } else { INSET };
    let panel_top = if own_bar { chrome::HEIGHT - 4. } else { 0. };
    let card_height = h - s.class().foot() - INSET - card_top;
    // The list takes its other size where the change begins.
    let (list_w, list_h) = if kind == Panel::Dock {
        (PANEL, h - panel_top - s.class().page_end())
    } else {
        (PANEL - INSET + 16., card_height - 8.)
    };
    let mut list = queue::view(s, cx, list_w, false).h(list_h);
    if kind == Panel::Dock {
        // Beside the page it runs on under the bar, as the page does.
        crate::ui::past_bar(
            &mut list,
            s.class(),
            &["queue-scroll", "related-scroll"],
            0.,
        );
        list = list.clip_fade(0., 0., 0., FADE);
    }
    let x = w - PANEL;
    let frame = move |k: f32| {
        let size = [PANEL - INSET * k, h - (h - card_height) * k];
        [x, card_top * k, size[0], size[1]]
    };
    let t = &s.theme;
    let base = t.panel;
    let card = if s.frosted.get() {
        // The card floats over the already blurred cover field.
        if t.themed {
            base.alpha(if t.dark { 0.42 } else { 0.50 })
        } else {
            Color::srgba(if t.dark { 0x1212166b } else { 0xffffff80 })
        }
    } else if !t.high_contrast
        && let Some(field) = crate::art::current_field(s)
    {
        let (tone, amount) = if t.themed {
            (t.bg, if t.dark { 0.55 } else { 0.6 })
        } else if t.dark {
            (Color::BLACK, 0.3)
        } else {
            (Color::WHITE, 0.5)
        };
        field.mean.mix(tone, amount)
    } else {
        base
    };
    // A docked panel shares the frame material. As it becomes a card
    // its own fill replaces the backdrop and the divider fades away.
    let fill = move |k: f32| {
        if transparent {
            card.alpha(card.a * k)
        } else {
            base.mix(card, k)
        }
    };
    let border = t.border;
    let divider = t.overlay(0.102, 0.102);
    let panel = col().key("queue-panel").hit();
    let k = f32::from(kind == Panel::Card);
    let [x, y, width, height] = frame(k);
    if kind == Panel::Turning {
        // No element can change its corners between two views, so its ground
        // is a drawing.
        let ground = f.follow_shape(move |at, shape| {
            let k = at.rise;
            let [_, _, width, height] = frame(k);
            let mut shape =
                shape
                    .view_box(PANEL, h)
                    .rounded_rect([0., 0., width, height], RADIUS * k, fill(k));
            if !transparent {
                let ink = divider.alpha(divider.a * (1. - k));
                shape = shape.rect([0., 0., 1., height], ink);
            }
            let edge = [0.5, 0.5, width - 1., height - 1.];
            let corners = [(RADIUS * k - 0.5).max(0.); 4];
            let line = rounded_rect_points(edge, corners);
            shape.stroke_with(line, true, 1., LineCap::Butt, border.alpha(border.a * k))
        });
        return panel
            .absolute(x, y)
            .size(width, height)
            .live_rect(&f.follow(move |at| {
                let [x, y, width, height] = frame(at.rise);
                [x + away(at), y, width, height]
            }))
            .child(
                canvas_live(&ground)
                    .key("queue-ground")
                    .absolute(0., 0.)
                    .size(PANEL, h)
                    .a11y_hidden(),
            )
            .child(
                list.absolute(0., 0.)
                    .live_offset(&f.follow(move |at| [-8. * at.rise, panel_top * (1. - at.rise)])),
            );
    }
    let mut panel = panel
        .absolute(x, y)
        .size(width, height)
        .fill(fill(k))
        .live_offset(&f.follow(move |at| [away(at), 0.]));
    if kind == Panel::Card {
        panel = panel.radius(RADIUS).border(1., border);
        if f.card().value() == 1. {
            panel = panel.shadow(
                8.,
                28.,
                Color::srgb(0).alpha(if t.dark { 0.42 } else { 0.10 }),
            );
        }
    } else if !transparent {
        panel = panel.child(el().absolute(0., 0.).w(1.).h_full().fill(divider));
    }
    panel.child(list.absolute(-8. * k, panel_top * (1. - k)))
}

/// Up next over the page or the song in a narrow window.
pub(crate) fn sheet(s: &State, cx: &mut Cx<State>, f: &Frame) -> Option<El> {
    let sheet = f.sheet();
    if !sheet.open() && !sheet.moving() {
        return None;
    }
    let (w, h) = cx.window_size();
    let bar_top = h - f.layout.class.foot();
    let width = (w - 2. * INSET).min(640.);
    let height = bar_top - SHEET_TOP - 8.;
    let mut overlay = col()
        .key("queue-overlay")
        .absolute(0., 0.)
        .size(w, h)
        .clip_rounded(0.);
    let shade = if s.theme.dark { 0.502 } else { 0.18 };
    overlay = overlay.child(
        el().absolute(0., 0.)
            .size(w, h)
            .live_fill(&f.follow(move |at| Color::srgb(0).alpha(shade * at.shade)))
            .hit()
            .on_press(State::toggle_queue)
            .on_wheel(|_: &mut State, _, _| true),
    );
    let panel = col()
        .key("queue-panel")
        .absolute(w - INSET - width, SHEET_TOP)
        .size(width, height)
        .live_offset(&f.follow(move |at| [0., (height + 8.) * (1. - at.sheet)]))
        .radius(16.)
        .fill(s.theme.panel)
        .border(1., s.theme.border)
        .on_press(|_: &mut State, tx: &mut Tx| tx.live_only())
        .role("group")
        .child(queue::view(s, cx, width, true).h(height - 12.));
    overlay = overlay.child(crate::frosted::Surface::Sheet.apply(s, panel));
    Some(overlay)
}

#[cfg(all(test, feature = "probe"))]
mod tests;

#[cfg(all(test, feature = "probe"))]
#[test]
fn up_next_morphs_in_place_and_escape_recedes_to_the_bar() {
    use rune::{Env, Key, KeyEvent, tooling::HeadlessScopeGuard};
    let _scope = HeadlessScopeGuard::enter();
    let mut state = crate::probe::start("queue", true).unwrap();
    state.settings.nowplaying_side_open = true;
    state.settings.reduce_motion = featherplay_store::ReduceMotion::Off;
    let mut rt = crate::shell::app(state).headless_runtime((1600., 1000.), Env::new(true, 1.));
    rt.frame(0.);
    let mut previous = rt.presented("upcoming-0").unwrap().0;
    for entering in [true, false] {
        if entering {
            rt.click("bar-cover");
        } else {
            let escape = KeyEvent::from(Key::Escape);
            rt.key(escape.clone());
            rt.key_up(escape);
            rt.frame(0.);
        }
        let mut moved = 0;
        let mut resized = 0;
        for i in 1..=120 {
            rt.frame(1. / 240.);
            let row = rt.presented("upcoming-0").unwrap().0;
            if previous[0] != row[0] || previous[1] != row[1] {
                moved += 1;
            }
            if previous[2..] != row[2..] {
                resized += 1;
            }
            previous = row;
            let ([x, _, _, _], _) = rt.presented("queue-panel").unwrap();
            assert!((x - 1200.).abs() < 0.1);
            if i == 6 {
                let stage = rt
                    .elements()
                    .into_iter()
                    .find(|e| e.key.as_deref() == Some("now-stage"))
                    .unwrap();
                assert!(
                    rt.find("home").is_some(),
                    "rail must outlive the start of the fade"
                );
                assert!(stage.scale > 0.96 && stage.scale < 1.);
                let elements = rt.elements();
                let light = elements
                    .iter()
                    .find(|e| e.key.as_deref() == Some("now-rise"))
                    .unwrap()
                    .rect;
                assert!(light[1] > 0. && light[1] < 1000.);
            }
            if !entering && i > 117 {
                assert!(rt.find("now-stage").is_none());
            }
        }
        assert!(
            moved > 5 && resized <= 1,
            "row moved {moved} times and resized {resized} times"
        );
        let ([_, _, width, _], _) = rt.presented("queue-panel").unwrap();
        assert_eq!(width, if entering { 390. } else { 400. });
    }
    assert_eq!(rt.state.page, crate::Page::Home);
}

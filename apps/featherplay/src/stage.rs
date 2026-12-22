//! The song on the whole window: the cover or the lyrics, with Up next as a
//! card beside them, or as a sheet in a narrow window. `scene` decides when
//! each is there and how far on its way. When the widths agree the docked Up
//! next and the card are one panel, whose background changes shape. The list
//! in it only changes size where the change begins.

use rune::{Color, Cx, El, Tx, col, el};

use crate::scene::Frame;
use crate::{State, chrome, controls, queue};

const INSET: f32 = 10.;
const BAR_CLEAR: f32 = 98.;
const SHEET_TOP: f32 = 72.;

/// Its light, its header and the cover or the lyrics.
pub(crate) fn song(
    s: &State,
    cx: &mut Cx<State>,
    f: &Frame,
    header: impl FnOnce(f32) -> (El, Option<El>),
) -> El {
    let (w, h) = cx.window_size();
    let own_bar = !s.settings.system_title_bar;
    let k = f.rise();
    let end = w - f.layout.card * f.card().value();
    let mut field = col()
        .key("now-field")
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
    // The light stays put. Only what stands in it grows, pivoting on the
    // centre of the bar's cover.
    let (header, note) = header(end);
    let stage = col()
        .key("now-stage")
        .absolute(0., 0.)
        .size(w, h)
        .origin(54. / w, (h - 54.) / h)
        .scale(0.96 + 0.04 * k)
        .child(header)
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
                    end,
                    h - BAR_CLEAR - (if own_bar { 64. } else { 72. }) - 24.,
                    f.words(),
                )),
        )
        .child(el().h(BAR_CLEAR))
        .children(note);
    #[cfg(all(test, feature = "probe"))]
    let stage = match crate::probe::glass::travel() {
        Some(travel) => stage.scale(1. - travel * (1. - k)),
        None => stage,
    };
    field.child(stage)
}

/// Up next docked beside the library, and as the song's card. One panel is
/// both when their widths agree.
pub(crate) fn panels(
    s: &State,
    cx: &mut Cx<State>,
    f: &Frame,
    transparent: bool,
) -> (Option<El>, Option<El>) {
    let w = cx.window_size().0;
    let (side, card) = (f.side(), f.card());
    let there = |m: crate::ui::motion::Motion| m.open() || m.moving();
    if f.layout.compact {
        return (None, None);
    }
    let k = f.rise();
    let same = there(side) && there(card) && f.layout.panel == f.layout.card;
    if same && f.song_shown() {
        let out = side.value() + (card.value() - side.value()) * k;
        let x = w - f.layout.panel * out;
        let one = panel(s, cx, x, f.layout.panel, k, card.value() == 1., transparent);
        return (None, Some(one));
    }
    // A covered list would mount the same rows as the card a second time.
    let dock = (there(side) && !f.covered()).then(|| {
        let x = w - f.layout.panel * side.value();
        panel(s, cx, x, f.layout.panel, 0., false, transparent)
    });
    let card = (f.song_shown() && there(card)).then(|| {
        // It sets off about 40 ms behind the cover.
        let arrival = ((k - 0.2) / 0.8).max(0.);
        let x = w - f.layout.card * card.value() + 24. * (1. - arrival);
        panel(s, cx, x, f.layout.card, 1., card.value() == 1., transparent)
            .key("queue-card")
            .layer_opacity(arrival)
    });
    (dock, card)
}

fn panel(
    s: &State,
    cx: &mut Cx<State>,
    x: f32,
    width: f32,
    k: f32,
    settled: bool,
    transparent: bool,
) -> El {
    let h = cx.window_size().1;
    let own_bar = !s.settings.system_title_bar;
    let card_top = if own_bar { chrome::HEIGHT } else { INSET };
    let panel_top = if own_bar { chrome::HEIGHT - 4. } else { 0. };
    let card_bottom = h - BAR_CLEAR - INSET;
    let (list_w, list_h) = if k > 0. {
        (width - INSET + 16., card_bottom - card_top - 8.)
    } else {
        (width, h - panel_top - BAR_CLEAR)
    };
    let t = &s.theme;
    // A docked panel shares the frame material. As it becomes a card
    // its own fill replaces the backdrop and the divider fades away.
    let card_fill = |color: Color| {
        if transparent {
            color.alpha(color.a * k)
        } else {
            t.panel.mix(color, k)
        }
    };
    let mut panel = col()
        .key("queue-panel")
        .absolute(x, card_top * k)
        .size(width - INSET * k, h - (h - card_bottom + card_top) * k)
        .fill(if k > 0. && s.frosted.get() {
            // The card floats over the already blurred cover field.
            let glass = if t.themed {
                t.panel.alpha(if t.dark { 0.42 } else { 0.50 })
            } else {
                Color::srgba(if t.dark { 0x1212166b } else { 0xffffff80 })
            };
            card_fill(glass)
        } else if k > 0.
            && !t.high_contrast
            && let Some(field) = crate::art::current_field(s)
        {
            let (tone, amount) = if t.themed {
                (t.bg, if t.dark { 0.55 } else { 0.6 })
            } else if t.dark {
                (Color::BLACK, 0.3)
            } else {
                (Color::WHITE, 0.5)
            };
            card_fill(field.mean.mix(tone, amount))
        } else if transparent {
            t.panel.alpha(k)
        } else {
            t.panel
        })
        .radius(20. * k)
        .hit();
    if k > 0. {
        panel = panel.border(1., t.border.alpha(t.border.a * k));
    }
    if k < 1. && !transparent {
        let ink = 0.102 * (1. - k);
        panel = panel.child(
            el().absolute(0., 0.)
                .w(1.)
                .h_full()
                .fill(t.overlay(ink, ink)),
        );
    }
    if k == 1. && settled {
        panel = panel.shadow(
            8.,
            28.,
            Color::srgb(0).alpha(if t.dark { 0.42 } else { 0.10 }),
        );
    }
    panel.child(
        queue::view(s, cx, list_w, false)
            .absolute(-8. * k, panel_top * (1. - k))
            .h(list_h),
    )
}

/// Up next over the page or the song in a narrow window.
pub(crate) fn sheet(s: &State, cx: &mut Cx<State>, f: &Frame) -> Option<El> {
    let sheet = f.sheet();
    if !sheet.open() && !sheet.moving() {
        return None;
    }
    let (w, h) = cx.window_size();
    let bar_top = h - BAR_CLEAR;
    let width = (w - 2. * INSET).min(640.);
    let height = bar_top - SHEET_TOP - 8.;
    let y = bar_top - (height + 8.) * sheet.value();
    let mut overlay = col()
        .key("queue-overlay")
        .absolute(0., 0.)
        .size(w, bar_top)
        .clip_rounded(0.);
    let shade = if s.theme.dark { 0.502 } else { 0.18 };
    overlay = overlay.child(
        el().absolute(0., 0.)
            .size(w, bar_top)
            .fill(Color::srgb(0).alpha(shade * f.shade()))
            .hit()
            .on_press(State::toggle_queue)
            .on_wheel(|_: &mut State, _, _| true),
    );
    let panel = col()
        .key("queue-panel")
        .absolute(w - INSET - width, y)
        .size(width, height)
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
            rt.click("bar-current");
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
                let field = elements
                    .iter()
                    .find(|e| e.key.as_deref() == Some("now-field"))
                    .unwrap()
                    .layer_opacity;
                assert!(field > 0. && field < 1.);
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

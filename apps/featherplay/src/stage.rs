//! Now playing and the frame share one Up next panel when the widths agree.
//! Its background changes shape, but the list only changes size at handover.

use std::cell::Cell;
use std::time::Duration;

use rune::{Color, Cx, El, Tx, col, el};

use crate::ui::motion::{DRAWER, EASE_OUT, Slide};
use crate::{State, chrome, controls, lyrics, queue};

const INSET: f32 = 10.;
const BAR_CLEAR: f32 = 98.;
const SHEET_TOP: f32 = 72.;
const OPEN: f64 = 0.240;
const CLOSE: f64 = 0.192;

#[derive(Clone, Copy, PartialEq)]
struct Layout {
    compact: bool,
    immersive: bool,
    reduced: bool,
    panel: f32,
    card: f32,
}

#[derive(Default, Clone, Copy)]
struct Slides {
    stage: Slide,
    lyrics: Slide,
    side: Slide,
    card: Slide,
    sheet: Slide,
    shade: Slide,
    arrival: Slide,
}

impl Slides {
    fn update(&mut self, s: &State, layout: Layout, now: f64, snap: bool) {
        let stage = s.page.is_stage() && !layout.immersive;
        let beside = !layout.compact && !layout.immersive;
        let card = beside && s.settings.nowplaying_side_open;
        let twin = card && s.settings.queue_open && layout.panel == layout.card;
        let side = beside && s.settings.queue_open && (!stage || twin);
        let sheet = layout.compact && !layout.immersive && s.queue_visible();
        let snap = snap || layout.immersive || s.hidden;
        let entering = stage && !self.stage.open;
        let full = lyrics::showing(s);
        if snap || layout.reduced || entering {
            self.lyrics.snap(full);
        } else if stage {
            self.lyrics
                .tick(full, now, 0.300, rune::Easing::cubic(0.77, 0., 0.175, 1.));
        }
        for (slide, open) in [
            (&mut self.stage, stage),
            (&mut self.side, side),
            (&mut self.card, card),
            (&mut self.sheet, sheet),
        ] {
            if snap || layout.reduced {
                slide.snap(open);
            } else {
                slide.tick(open, now, if open { OPEN } else { CLOSE }, DRAWER);
            }
        }
        if !stage && self.stage.value == 0. {
            self.lyrics.snap(false);
        }
        self.shade.scrim(sheet, now, layout.reduced, snap);
        // A newly mounted card follows the cover by 40 ms. A card already
        // on screen starts in place, including a reversal before it leaves.
        if snap || twin || !card || (!stage && self.stage.value <= 0.12) {
            self.arrival.snap(true);
        } else if entering && (layout.reduced || self.stage.value == 0.) {
            self.arrival.snap(false);
            self.arrival.start = now + 0.04;
            self.arrival.open = true;
        } else if now >= self.arrival.start {
            self.arrival
                .tick(true, now, if layout.reduced { 0.12 } else { 0.2 }, EASE_OUT);
        }
    }

    fn moving(self) -> bool {
        self.stage.moving()
            || self.lyrics.moving()
            || self.side.moving()
            || self.card.moving()
            || self.sheet.moving()
            || self.shade.moving()
            || self.arrival.moving()
    }
}

#[derive(Default)]
pub(crate) struct Motion {
    layout: Cell<Option<Layout>>,
    slides: Cell<Slides>,
}

impl Motion {
    pub(crate) fn holds_lyrics(&self) -> bool {
        self.slides.get().lyrics.value > 0.
    }

    pub(crate) fn close_sheet(&self) {
        let mut slides = self.slides.get();
        slides.sheet.snap(false);
        slides.shade.snap(false);
        self.slides.set(slides);
    }

    pub(crate) fn moving(&self) -> bool {
        self.slides.get().moving()
    }
}

pub(crate) fn layout_width(s: &State, width: f32) -> (f32, f32) {
    let panel = s.stage.layout.get().map_or(0., |layout| layout.card);
    let settled = if s.stage.slides.get().card.open {
        width - panel
    } else {
        width
    };
    (settled, panel)
}

/// Keep the artwork request at one of the two settled sizes while the card
/// slides. The stage can scale that image from frame to frame.
pub(crate) fn cover(s: &State, width: f32, available: f32) -> (f32, f32) {
    let card = s.stage.slides.get().card;
    let panel = s.stage.layout.get().map_or(0., |layout| layout.card);
    let closed = available
        .min((width * 0.32).clamp(440., 560.))
        .min(width - 48.);
    let open = available.min(440.).min(width - panel - 48.);
    (
        if card.open { open } else { closed },
        closed + (open - closed) * card.value,
    )
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let Some(layout) = s.stage.layout.get() else {
        return false;
    };
    let mut slides = s.stage.slides.get();
    let was_moving = slides.moving();
    let held = slides.lyrics.value > 0.;
    slides.update(s, layout, tx.clock(), false);
    s.stage.slides.set(slides);
    if held && slides.lyrics.value == 0. {
        lyrics::sync(s);
    }
    if slides.moving() {
        tx.wake_after(Duration::ZERO);
        true
    } else {
        was_moving
    }
}

pub(crate) struct Frame {
    pub(crate) push: f32,
    pub(crate) open: bool,
    pub(crate) k: f32,
    layout: Layout,
    slides: Slides,
    own_bar: bool,
    transparent: bool,
}

impl Frame {
    pub(crate) fn new(
        s: &State,
        cx: &Cx<State>,
        immersive: bool,
        compact: bool,
        background: Color,
    ) -> Self {
        let width = cx.window_size().0;
        let layout = Layout {
            compact,
            immersive,
            reduced: cx.is_reduced_motion(),
            panel: if width >= 1280. { 400. } else { 340. },
            card: if width >= 1100. { 400. } else { 340. },
        };
        let mut slides = s.stage.slides.get();
        if s.stage.layout.replace(Some(layout)) != Some(layout) {
            // First paint, resize across a breakpoint or changed accessibility
            // setting. The new layout has no old edge to glide from.
            slides.update(s, layout, 0., true);
            s.stage.slides.set(slides);
        }
        // Keyboard focus is resolved against the tree built by the input
        // handler, before the next animation step. Mount its targets now.
        let open = s.page.is_stage() && !immersive;
        Self {
            push: if open {
                0.
            } else {
                layout.panel * slides.side.value
            },
            open,
            k: slides.stage.value,
            layout,
            slides,
            own_bar: !s.settings.system_title_bar,
            transparent: background.a == 0.,
        }
    }

    pub(crate) fn layers(
        &self,
        s: &State,
        cx: &mut Cx<State>,
        mut root: El,
        fading_shell: Option<El>,
        header: impl FnOnce(f32) -> (El, Option<El>),
    ) -> El {
        let (w, h) = cx.window_size();
        let leaving = !self.open && self.k > 0.12;
        let opacity = if self.open {
            1.
        } else {
            ((self.k - 0.12) / 0.88).max(0.)
        };
        if self.open || leaving {
            let end = w - self.layout.card * self.slides.card.value;
            let mut field = col()
                .key("now-field")
                .absolute(0., 0.)
                .size(w, h)
                .instant_changes()
                .fill(s.theme.bg)
                .layer_opacity(opacity);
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
            // Keep the backdrop opaque on entry. Only the stage scales,
            // pivoting on the centre of the bar's cover.
            let (header, note) = header(end);
            let stage = col()
                .key("now-stage")
                .absolute(0., 0.)
                .size(w, h)
                .origin(54. / w, (h - 54.) / h)
                .scale(0.96 + 0.04 * self.k)
                .layer_opacity(if self.open { self.k } else { 1. })
                .child(header)
                .child(
                    col()
                        .w(end)
                        .grow(1.)
                        .min_h(0.)
                        .pt(if self.own_bar { 16. } else { 24. })
                        .pb(24.)
                        .child(controls::now_playing(
                            s,
                            cx,
                            end,
                            h - BAR_CLEAR - (if self.own_bar { 64. } else { 72. }) - 24.,
                            self.slides.lyrics.value,
                        )),
                )
                .child(el().h(BAR_CLEAR))
                .children(note);
            #[cfg(all(test, feature = "probe"))]
            let stage = match crate::probe::glass::travel() {
                Some(travel) => stage.scale(1. - travel * (1. - self.k)),
                None => stage,
            };
            field = field.child(stage);
            if leaving {
                field = field.inert();
            }
            root = root.child(field);
            if leaving {
                root = root.child(
                    el().absolute(0., 0.)
                        .size(w, h - BAR_CLEAR)
                        .on_press(|_: &mut State, tx: &mut Tx| tx.live_only())
                        .role("group"),
                );
            }
        }
        // The returning shell fades above the backdrop and below Up next.
        root = root.children(fading_shell);
        if self.layout.compact {
            return self.sheet(s, cx, root);
        }
        let twin =
            self.slides.card.open && self.slides.side.open && self.layout.panel == self.layout.card;
        let side = self.slides.side;
        let card = self.slides.card;
        let show_card = !twin && (self.open || leaving) && (card.open || card.moving());
        if show_card {
            let arrival = self.slides.arrival.value;
            let offset = if self.layout.reduced {
                0.
            } else {
                24. * (1. - arrival)
            };
            let x = w - self.layout.card * card.value + offset;
            let mut panel = self
                .panel(s, cx, x, self.layout.card, 1.)
                .layer_opacity(opacity * arrival);
            if leaving && (side.open || side.moving()) {
                panel = panel.key("departing-card");
            }
            if !self.open || !card.open {
                panel = panel.inert();
            }
            root = root.child(panel);
        }
        if (side.open || side.moving()) && (self.k < 1. || twin || !self.open) {
            let x = w - self.layout.panel * side.value;
            let mut panel = self.panel(s, cx, x, self.layout.panel, if twin { self.k } else { 0. });
            if show_card && self.open {
                panel = panel.key("departing-panel");
            }
            if !side.open {
                panel = panel.inert();
            }
            root = root.child(panel);
        }
        root
    }

    fn panel(&self, s: &State, cx: &mut Cx<State>, x: f32, width: f32, k: f32) -> El {
        let h = cx.window_size().1;
        let card_top = if self.own_bar { chrome::HEIGHT } else { INSET };
        let panel_top = if self.own_bar {
            chrome::HEIGHT - 4.
        } else {
            0.
        };
        let card_bottom = h - BAR_CLEAR - INSET;
        let card = if self.open { k > 0. } else { k >= 1. };
        let (list_w, list_h) = if card {
            (width - INSET + 16., card_bottom - card_top - 8.)
        } else {
            (width, h - panel_top - BAR_CLEAR)
        };
        let t = &s.theme;
        // A docked panel shares the frame material. As it becomes a card
        // its own fill replaces the backdrop and the divider fades away.
        let card_fill = |color: Color| {
            if self.transparent {
                color.alpha(color.a * k)
            } else {
                t.panel.mix(color, k)
            }
        };
        let mut panel = col()
            .key("queue-panel")
            .instant_changes()
            .absolute(x, card_top * k)
            .size(width - INSET * k, h - (h - card_bottom + card_top) * k)
            .fill(if k > 0. && s.frosted.get().is_some() {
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
            } else if self.transparent {
                t.panel.alpha(k)
            } else {
                t.panel
            })
            .radius(20. * k)
            .hit();
        if k > 0. {
            panel = panel.border(1., t.border.alpha(t.border.a * k));
        }
        if k < 1. && !self.transparent {
            let ink = 0.102 * (1. - k);
            panel = panel.child(
                el().absolute(0., 0.)
                    .w(1.)
                    .h_full()
                    .fill(t.overlay(ink, ink)),
            );
        }
        if k == 1. && self.slides.card.value == 1. {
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

    fn sheet(&self, s: &State, cx: &mut Cx<State>, root: El) -> El {
        let sheet = self.slides.sheet;
        if !sheet.open && !sheet.moving() {
            return root;
        }
        let (w, h) = cx.window_size();
        let bar_top = h - BAR_CLEAR;
        let width = (w - 2. * INSET).min(640.);
        let height = bar_top - SHEET_TOP - 8.;
        let y = bar_top - (height + 8.) * sheet.value;
        let mut overlay = col()
            .key("queue-overlay")
            .instant_changes()
            .absolute(0., 0.)
            .size(w, bar_top)
            .clip_rounded(0.);
        let shade = if s.theme.dark { 0.502 } else { 0.18 };
        overlay = overlay.child(
            el().absolute(0., 0.)
                .size(w, bar_top)
                .fill(Color::srgb(0).alpha(shade * self.slides.shade.value))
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
        root.child(if sheet.open { overlay } else { overlay.inert() })
    }
}

#[cfg(test)]
#[test]
fn drawer_reverses_from_its_last_frame() {
    let mut slide = Slide::default();
    slide.tick(true, 0., OPEN, DRAWER);
    slide.tick(true, 0.04, OPEN, DRAWER);
    let before = slide.value;
    assert!(before > 0. && before < 1.);
    slide.tick(false, 0.05, CLOSE, DRAWER);
    assert_eq!(before, slide.value);
    slide.tick(false, 0.08, CLOSE, DRAWER);
    assert!(slide.value > 0. && slide.value < before);
    slide.tick(false, 0.05 + CLOSE, CLOSE, DRAWER);
    assert!(!slide.moving());
    assert_eq!(slide.value, 0.);
}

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
        for i in 1..=64 {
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
                assert_eq!(rt.find("leaving-sidebar").is_some(), entering);
                assert!(stage.scale > 0.96 && stage.scale < 1.);
                assert!(stage.layer_opacity > 0. && stage.layer_opacity < 1.);
            }
            if !entering && i >= 22 {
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

//! Shared typography, controls and paint for the player windows.

mod icons;
pub(crate) mod light;
pub(crate) mod look;
pub mod motion;
pub(crate) mod parts;
pub(crate) mod size;
mod theme;
pub(crate) mod tint;
pub(crate) mod tokens;

pub use icons::{Icon, brand};
pub use theme::Theme;
#[cfg(feature = "probe")]
pub(crate) use theme::use_text;
pub use theme::{ThemeFile, clip, read_themes, theme_files, use_themes};

use featherplay_core::text::plain;
use parts::slots::{self, Ground, Slots};
use rune::{Color, El, Family, ScrollSpec, TextStyle, col, el, row, text};

pub const FONTS: &[&[u8]] = &[
    include_bytes!("../ui/fonts/manrope/Manrope-Variable.ttf"),
    include_bytes!("../ui/fonts/inter/Inter-Latin.ttf"),
];

pub(super) const fn font(size: f32, weight: f32) -> rune::TextStyle {
    let face = if cfg!(windows) {
        "Segoe UI Variable Text"
    } else {
        "Inter"
    };
    rune::TextStyle::new(size, weight).family(rune::Family::Named(face))
}

pub(crate) fn meta(t: &Theme, value: &str) -> El {
    text(plain(value).as_ref())
        .font(font(12., 400.).lh(16.))
        .color(t.dim)
        .truncate()
}

pub(crate) fn line(value: &str, size: f32, weight: f32, color: Color) -> El {
    text(value)
        .font(font(size, weight).lh(size * 1.5))
        .color(color)
        .truncate()
}

pub fn body(t: &Theme, value: &str) -> El {
    line(&plain(value), 14., 400., t.text)
}

pub fn muted(t: &Theme, value: &str) -> El {
    line(&plain(value), 13., 400., t.dim)
}

pub fn track_duration(t: &Theme, duration: std::time::Duration) -> El {
    track_duration_at(t, duration, 12.)
}

pub(crate) fn track_duration_at(t: &Theme, duration: std::time::Duration, size: f32) -> El {
    let sec = duration.as_secs();
    let clock = if sec >= 3600 {
        format!("{}:{:02}:{:02}", sec / 3600, sec / 60 % 60, sec % 60)
    } else {
        format!("{}:{:02}", sec / 60, sec % 60)
    };
    line(&clock, size, 400., t.dim)
}

pub fn title(t: &Theme, value: &str, size: f32) -> El {
    let value = plain(value);
    let value = value.as_ref();
    // Track names in compact rows use the label face.
    if size < 18. {
        return line(value, size, 600., t.text);
    }
    heading(t, value, size, size * 1.25)
}

pub(crate) fn heading(t: &Theme, value: &str, size: f32, leading: f32) -> El {
    let style = TextStyle::new(size, 700.)
        .family(Family::Named("Manrope"))
        .lh(leading)
        .tracking(if size >= 24. { -0.015 * size } else { 0. });
    text(value)
        .font(style)
        .color(t.text)
        .truncate()
        .role("heading")
        .label(value)
}

pub fn section(t: &Theme, value: &str) -> El {
    title(t, value, 20.)
}

// The keyboard ring stays separate from the fill so selection and focus are
// visible together. The shell handles Space for playback.
pub(crate) fn target(t: &Theme, id: &str, label: &str) -> El {
    let target = row()
        .key(id)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .focus_ring(2., 2., t.accent)
        .hit()
        .center_y();
    if t.hover_held {
        target.hover_passes_below()
    } else {
        target
    }
}

// Rune composites overlays on top of one another. Only add the difference
// when moving from one state to another with the same ink.
fn over(base: Color, state: Color) -> Color {
    state.alpha((state.a - base.a) / (1. - base.a))
}

/// Rows and links change colour without shrinking their contents.
pub fn hit(t: &Theme, id: &str, label: &str) -> El {
    let base = target(t, id, label).radius(8.);
    motion::row(if t.hover_held {
        base.press(t.pressed())
    } else {
        base.hover(t.hover).press(over(t.hover, t.pressed()))
    })
}

// The face has its own press track. Its colour returns in 100 ms while
// the whole control, including its contents, springs back more slowly.
pub(crate) fn face(
    t: &Theme,
    base: El,
    radius: f32,
    scale: f32,
    (hover, pressed): (Color, Color),
) -> El {
    let response = motion::fade(motion::HOVER);
    let mut base = motion::press(base, scale)
        .center()
        .radius(radius)
        .press_group();
    let mut layer = el()
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .radius(radius)
        .group_press()
        .press_fill(pressed)
        .press_motion(response, response);
    // Hover may still reach a group through its scrollable ancestor.
    if !t.hover_held {
        base = base.hover_group_pointer().hover_motion(response, response);
        layer = layer.group_fill(hover);
    }
    base.child(layer)
}

fn control(t: &Theme, id: &str, label: &str, active: bool) -> El {
    let base = target(t, id, label);
    if active {
        base.a11y_selected(true)
    } else if t.high_contrast {
        base.border(1., t.border)
    } else {
        base
    }
}

pub fn button(t: &Theme, id: &str, label: &str, active: bool) -> El {
    let ink = if active { t.on_solid } else { t.text };
    let base = control(t, id, label, active);
    let (fill, states) = if active {
        (t.solid, t.solid_states())
    } else {
        let selected = t.selected();
        let (hover, pressed) = t.tonal_states();
        (selected, (over(selected, hover), over(selected, pressed)))
    };
    face(t, base.fill(fill), 16., 0.96, states)
        .h(32.)
        .px(14.)
        .shrink()
        .child(line(label, 14., 600., ink).help_when_truncated(label))
}

/// A row of which one is chosen, before the new design. An outlined one is
/// clear at rest, so its hover and press need the full overlay, unlike those of
/// a tonal button.
pub(crate) struct Chips<'a> {
    pub key: &'a str,
    pub names: &'a [&'a str],
    pub chosen: Option<usize>,
    pub high: f32,
    pub size: f32,
    /// None for tonal ones.
    pub edge: Option<Color>,
    pub states: (Color, Color),
    pub still: bool,
}

impl<'a> Chips<'a> {
    pub fn outlined(t: &Theme, key: &'a str, names: &'a [&'a str], chosen: Option<usize>) -> Self {
        Self {
            key,
            names,
            chosen,
            high: 36.,
            size: 14.,
            edge: Some(t.border),
            states: (t.hover, t.pressed()),
            still: false,
        }
    }

    pub fn tonal(t: &Theme, key: &'a str, names: &'a [&'a str], chosen: Option<usize>) -> Self {
        let (selected, (hover, pressed)) = (t.selected(), t.tonal_states());
        Self {
            high: 32.,
            edge: None,
            states: (over(selected, hover), over(selected, pressed)),
            ..Self::outlined(t, key, names, chosen)
        }
    }

    pub fn still(self, still: bool) -> Self {
        Self { still, ..self }
    }

    pub fn wide(&self, pad: f32) -> Vec<f32> {
        let style = font(self.size, 600.);
        let wide = |name: &&str| slots::wide(name, style, pad);
        self.names.iter().map(wide).collect()
    }

    /// `ids` names each of them for a click, `does` gives it something to do.
    pub fn row(
        &self,
        t: &Theme,
        base: El,
        slots: &Slots,
        ids: &[&str],
        mut does: impl FnMut(usize, El) -> El,
    ) -> El {
        let radius = self.high * 0.5;
        let edge = self.edge.or(t.high_contrast.then_some(t.border));
        let rest = || {
            let rest = el().radius(radius);
            let rest = match self.edge {
                Some(_) => rest,
                None => rest.fill(t.selected()),
            };
            match edge {
                Some(edge) => rest.border(1., edge),
                None => rest,
            }
        };
        let lit = |i: usize| {
            let name = line(self.names[i], self.size, 600., t.on_solid);
            row().center().px(4.).child(name)
        };
        let ground = self.chosen.map(|at| Ground {
            at,
            el: el().radius(radius).fill(t.solid),
            radius,
            lit: &lit,
        });
        let names = self.names.iter().enumerate().map(|(i, name)| {
            let chosen = self.chosen == Some(i);
            let ink = self.edge.map_or(t.text, |_| t.dim);
            let states = if chosen {
                (Color::TRANSPARENT, Color::TRANSPARENT)
            } else {
                self.states
            };
            let name = line(name, self.size, 600., ink).help_when_truncated(*name);
            let name = motion::covered(name, chosen, self.still);
            // The grounds stay, so what lies on them keeps its size too.
            let one = face(t, target(t, ids[i], self.names[i]), radius, 1., states);
            does(i, one.a11y_selected(chosen).px(4.).child(name))
        });
        slots.row(base, self.key, Some(&rest), ground, self.still, names)
    }
}

pub fn icon_button(t: &Theme, id: &str, label: &str, glyph: Icon, active: bool) -> El {
    let base = control(t, id, label, active);
    face(t, base, 16., 0.96, (t.hover, t.pressed()))
        .size(32., 32.)
        .fill(if active {
            t.selected()
        } else {
            Color::TRANSPARENT
        })
        .help(t.tooltip(label))
        .child(glyph.element(21., t.text))
}

/// Both glyphs stay mounted through a toggle, even when it came from a key
/// or media control. The shape and rotation can reverse in flight.
pub fn play_button(
    t: &Theme,
    id: &str,
    label: &str,
    size: f32,
    playing: Option<bool>,
    moving: bool,
) -> El {
    let enabled = playing.is_some();
    let playing = playing.unwrap_or(false);
    let radius = size * if playing { 0.3 } else { 0.5 };
    let glyph = |icon: Icon, shown: bool, turn: f32| {
        let hidden = moving && !shown;
        let glyph = icon
            .element(size * 0.5, if enabled { t.on_solid } else { t.dim })
            .absolute(size * 0.25, size * 0.25)
            .opacity(if shown { 1. } else { 0. })
            .opacity_motion(motion::fade(if moving {
                motion::FAST
            } else {
                motion::REDUCED_FAST
            }))
            .scale(if hidden { 0.6 } else { 1. })
            .icon_rotation(if hidden { turn } else { 0. });
        motion::moves("play", glyph)
    };
    let base = target(t, id, label)
        .size(size, size)
        .disabled(!enabled)
        .fill(if enabled { t.solid } else { t.selected() })
        .motion(motion::MORPH);
    let disc = face(t, base, radius, 0.94, t.solid_states())
        .child(glyph(Icon::Play, !playing, std::f32::consts::FRAC_PI_2))
        .child(glyph(Icon::Pause, playing, -std::f32::consts::FRAC_PI_2));
    motion::moves("play", disc)
}

/// An outside wheel step dismisses the popup and stops there. Rune drops its
/// repost while the modal is mounted, then the same frame's poll runs close.
pub(crate) fn transient_popup(close: fn(&mut crate::State)) -> El {
    col()
        .modal(true, move |s: &mut crate::State| s.post().send(close))
        .modal_wheel_outside(true)
}

pub fn scroll(id: &str) -> El {
    let name = id.to_owned();
    crate::wheel::listen(plain_scroll(id), id).on_scroll_offset_state(
        move |s: &mut crate::State, position, tx| {
            crate::scene::scrolled(s, &name, position.offset[1]);
            crate::queue::scrolled(s, &name, position, tx);
        },
    )
}

/// Room under the last row of the page's own lists, which run on under the
/// player bar: the last row can be scrolled clear of it, and one that is asked
/// for or has the focus is. `more` is what stands above the bar as well.
pub(crate) fn past_bar(s: &crate::State, el: &mut El, lists: &[&str], more: f32) {
    if el.key_ref().is_some_and(|key| lists.contains(&key)) {
        let class = s.class();
        let room = class.foot() - class.page_end();
        let list = crate::wheel::past_bar(s, std::mem::replace(el, rune::el()), room);
        // A little more, for the ring round the last row.
        let end = rune::el()
            .key("list-end")
            .w_full()
            .h(room + 8.)
            .a11y_hidden();
        *el = list.child(end).scroll_margin(room + 24. + more);
        return;
    }
    for child in &mut el.children {
        past_bar(s, child, lists, more);
    }
}

pub fn plain_scroll(id: &str) -> El {
    col()
        .key(id)
        .grow(1.)
        .shrink()
        .min_h(0.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
}

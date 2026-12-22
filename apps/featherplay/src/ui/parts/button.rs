//! Buttons: round ones with an icon, the one solid Play, pills and words.

use rune::{LiveShape, Shape, canvas_live};

use super::*;

/// Where a round button stands. It decides the target, the ground inside it
/// and where the ring goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spot {
    /// In the player bar, side by side with the next.
    Bar,
    /// The same as the foot of what opened out of it.
    Foot,
    /// Beside Play in it: Previous and Next, then Shuffle and Repeat.
    Skip,
    Order,
    /// Over the song and its lyrics.
    Tool,
    /// Under the song's title, with more room around it for a finger.
    Song,
    /// In a section's head and a panel's.
    Head,
    /// At the end of a song's row.
    Row,
    /// Over a cover, on a ground of its own.
    Cover,
}

impl Spot {
    fn in_bar(self) -> bool {
        matches!(self, Self::Bar | Self::Foot | Self::Skip | Self::Order)
    }

    /// Width and height of the target, the ground's side, the icon's.
    fn size(self) -> (f32, f32, f32, f32) {
        match self {
            Self::Bar => (36., 40., 36., 19.),
            Self::Foot => (44., 44., 44., 19.),
            Self::Skip => (36., 40., 36., 22.),
            Self::Order => (36., 40., 36., 18.),
            Self::Tool => (36., 36., 36., 20.),
            Self::Song => (44., 44., 36., 20.),
            Self::Head => (30., 30., 30., 18.),
            Self::Row => (32., 32., 32., 18.),
            Self::Cover => (32., 32., 32., 18.),
        }
    }
}

/// How a button that is on shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum On {
    /// Not a switch: it does something once.
    #[default]
    Never,
    Off,
    /// By a ground: shuffle, lyrics, an open menu.
    Tone,
    /// By its filled icon alone: Like, Not for me.
    Icon,
}

pub(crate) fn round(look: &Look, inks: Inks, spot: Spot, say: Say<'_>, glyph: Glyph, on: On) -> El {
    marked(look, inks, spot, say, on, |size, ink| glyph.el(size, ink))
}

/// The same with an icon that is drawn, in the size and the ink it is given.
pub(crate) fn marked(
    look: &Look,
    inks: Inks,
    spot: Spot,
    say: Say<'_>,
    on: On,
    mark: impl FnOnce(f32, Color) -> El,
) -> El {
    let (w, h, side, icon) = spot.size();
    let lit = matches!(on, On::Tone | On::Icon);
    let mut base = target(look, say, spot.in_bar() || spot == Spot::Row).size(w, h);
    base = base.radius(h * 0.5);
    if on != On::Never {
        base = base.checked(lit);
    }
    let mut ground = el()
        .absolute((w - side) * 0.5, (h - side) * 0.5)
        .size(side, side)
        .radius(side * 0.5);
    if spot.in_bar() {
        // The target is taller than its ground, and a ring round it is oval.
        base = base.no_focus_ring();
        // As a foot it stays as large as it was before that opened.
        let within = if spot == Spot::Foot { -6. } else { -2. };
        ground = ground.focus_ring_for(say.key, 2., within, look.ink);
    } else if spot == Spot::Song {
        base = base.no_focus_ring();
        ground = ground.focus_ring_for(say.key, 2., 0., look.ink);
    }
    let (rest, hover, mut ink, ink_hover) = match (spot, on) {
        (Spot::Cover, _) => {
            let (fill, ink) = look.over_cover;
            (fill, fill.alpha(1.), ink, ink)
        }
        (_, On::Tone) => (look.tone, look.tone_hover, inks.ink, inks.ink),
        (Spot::Skip, _) => (Color::TRANSPARENT, look.hover, inks.ink, inks.ink),
        (_, On::Icon) => (Color::TRANSPARENT, look.hover, inks.ink, inks.ink),
        _ => (Color::TRANSPARENT, look.hover, inks.ink2, inks.ink),
    };
    if on == On::Tone
        && let Some(edge) = look.edge
    {
        ground = ground.border(1., edge);
    }
    if say.live() {
        ground = ground.fill(rest).group_fill(hover);
        base = felt(base, 0.96);
    } else if spot == Spot::Cover {
        ground = ground.fill(rest);
    }
    if !say.live() {
        ink = ink.alpha(ink.a * 0.42);
    }
    let mut mark = mark(icon, ink);
    if say.live() {
        mark = mark.group_color(ink_hover);
    }
    told(base.child(ground).child(mark), say)
}

pub(crate) const PLAY: f32 = 44.;

/// Play at 0 and Pause at 1, on the icons' grid of 20. In between, the two
/// halves of the triangle are on their way to the two bars.
pub(crate) fn play_mark(shape: Shape, at: f32, ink: Color) -> Shape {
    const HALVES: [([[f32; 2]; 4], [f32; 2]); 2] = [
        (
            [[6.95, 3.75], [10.6, 6.27], [10.6, 13.73], [6.95, 16.25]],
            [5.5, 8.7],
        ),
        (
            [[10.6, 6.27], [16., 10.], [16., 10.], [10.6, 13.73]],
            [11.3, 14.5],
        ),
    ];
    let shape = shape.view_box(20., 20.);
    if at <= 0. {
        let whole = [[6.95, 3.75], [16., 10.], [6.95, 16.25]];
        return shape.fill(rounded(&whole, 0.75), ink);
    }
    HALVES
        .into_iter()
        .fold(shape, |shape, (half, [left, right])| {
            let bar = [[left, 3.8], [right, 3.8], [right, 16.2], [left, 16.2]];
            let mix = |a: f32, b: f32| a + (b - a) * at;
            let points: [[f32; 2]; 4] =
                std::array::from_fn(|i| [mix(half[i][0], bar[i][0]), mix(half[i][1], bar[i][1])]);
            shape.fill(rounded(&points, 0.75 * (1. - at)), ink)
        })
}

/// The same where nothing moves it.
#[cfg(feature = "probe")]
pub(crate) fn still_mark(playing: bool) -> impl FnOnce(Color) -> LiveShape {
    move |ink| LiveShape::new(play_mark(Shape::new(), f32::from(playing), ink))
}

/// A convex shape, clockwise, this much larger all round and round at its
/// corners.
fn rounded(points: &[[f32; 2]], by: f32) -> Vec<[f32; 2]> {
    const STEPS: usize = 6;
    let n = points.len();
    let away = |i: usize| {
        let ([ax, ay], [bx, by]) = (points[i % n], points[(i + 1) % n]);
        (ax - bx).atan2(by - ay)
    };
    let mut out = Vec::with_capacity(n * (STEPS + 1));
    for (i, [x, y]) in points.iter().enumerate() {
        let from = away(i + n - 1);
        let turn = (away(i) - from).rem_euclid(std::f32::consts::TAU);
        for step in 0..=STEPS {
            let (sin, cos) = (from + turn * step as f32 / STEPS as f32).sin_cos();
            out.push([x + by * cos, y + by * sin]);
        }
    }
    out
}

/// The one solid button of a view. Its icon and its shape follow what plays,
/// and a second press turns them round halfway: while it plays, a square with
/// round corners covers the circle.
///
/// `mark` draws the icon in the ink it is given.
pub(crate) fn play(
    look: &Look,
    say: Say<'_>,
    side: f32,
    playing: bool,
    still: bool,
    mark: impl FnOnce(Color) -> LiveShape,
) -> El {
    let live = say.live();
    let ink = if live {
        look.on_solid
    } else {
        look.ink2.alpha(0.42)
    };
    let size = (side * 0.48).round();
    let at = (side - size) * 0.5;
    let icon = canvas_live(&mark(ink))
        .absolute(at, at)
        .size(size, size)
        .inert()
        .a11y_hidden();
    let corner = (side * 0.32).round();
    let ground = |corner: f32| {
        let base = el().absolute(0., 0.).size(side, side).radius(corner);
        if live {
            let hover = look.solid.mix(look.on_solid, 0.1);
            base.fill(look.solid).group_fill(hover)
        } else {
            base.fill(look.tone)
        }
    };
    let square = ground(corner).opacity(f32::from(live && playing));
    let square = if still {
        square
    } else {
        motion::moves("play-shape", square.opacity_motion(motion::SLIDE))
    };
    let mut base = target(look, say, false)
        .size(side, side)
        .radius(if live && playing { corner } else { side * 0.5 });
    if live {
        base = felt(base, 0.96);
    } else if let Some(edge) = look.edge {
        base = base.border(1., edge);
    }
    let base = base.child(ground(side * 0.5)).child(square).child(icon);
    told(base, say)
}

/// A button with a word. A view has at most one that is solid. It keeps its
/// width unless the caller lets it shrink.
pub(crate) fn pill(look: &Look, say: Say<'_>, solid: bool, glyph: Option<Glyph>) -> El {
    let height = tokens::height::TAB;
    let live = say.live();
    let ink = match (live, solid) {
        (true, true) => look.on_solid,
        (true, false) => look.ink,
        _ => look.ink2,
    };
    let mut base = target(look, say, false)
        .h(height)
        .px(14.)
        .gap(8.)
        .radius(tokens::radius::control(height));
    base = match (live, solid) {
        (true, true) => felt(base.fill(look.solid), 0.97).hover(look.on_solid.alpha(0.1)),
        (true, false) => felt(base.fill(look.tone), 0.97).hover_fill(look.tone_hover),
        _ => base.fill(look.tone),
    };
    if !(live && solid)
        && let Some(edge) = look.edge
    {
        base = base.border(1., edge);
    }
    if let Some(glyph) = glyph {
        base = base.child(glyph.el(18., ink));
    }
    let word = super::say(say.name, Type::Button, ink).help_when_truncated(say.name);
    let base = base.child(word);
    match say.can {
        Can::No(why) => base.help(why),
        _ => base,
    }
}

/// A word that does something. The line under it comes with the pointer, and
/// stays when it stands among other text.
pub(crate) fn words(inks: Inks, look: &Look, say: Say<'_>, lined: bool) -> El {
    worded(inks, look, say, Type::Button, lined)
}

/// The same in the type of the text it stands with. The text is at the top of
/// a target that reaches 4 below it.
pub(crate) fn word(inks: Inks, look: &Look, say: Say<'_>, style: Type, lined: bool) -> El {
    worded(inks, look, say, style, lined).pb(4.)
}

fn worded(inks: Inks, look: &Look, say: Say<'_>, style: Type, lined: bool) -> El {
    let live = say.live();
    let ink = if lined && live { inks.ink } else { inks.ink2 };
    let rest = f32::from(lined);
    let mut line = el()
        .absolute(0., if style == Type::Button { 19. } else { 17. })
        .w_full()
        .h(1.)
        .fill(ink)
        .opacity(1.)
        .a11y_hidden();
    line = if live {
        line.group_opacity(rest, 1.).group_fill(inks.ink)
    } else {
        line.opacity(0.)
    };
    let word = super::say(say.name, style, ink).group_color(if live { inks.ink } else { ink });
    let mut base = target(look, say, false).h(24.).radius(4.).shrink();
    if live {
        base = felt(base, 1.);
    }
    let base = base.child(word).child(line);
    match say.can {
        Can::No(why) => base.help(why),
        _ => base,
    }
}

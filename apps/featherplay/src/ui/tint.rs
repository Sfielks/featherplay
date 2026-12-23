//! The colours of a list of places with a little of the accent in them, and
//! of the search beside it. This is the one place that decides them.

use std::sync::Arc;

use rune::Color;

use super::light::{Band, Cells, cast};
use super::look::{Look, laid};
use super::theme::{contrast, end};

/// What they are made from: the ground of the list and of the page, the ink, the
/// accent, and the cover if that decides the accent.
pub(crate) type Of = ([Color; 2], Color, Color, Option<Arc<str>>);

#[derive(Clone, Copy, Debug)]
pub(crate) struct Tint {
    /// Between the groups of the list.
    pub rule: Color,
    /// The names, what stands under them, and the icons.
    pub name: Color,
    pub hint: Color,
    pub symbol: Color,
    /// Under the chosen one, and all that stands on it.
    pub chosen: Color,
    pub on_chosen: Color,
    /// The mark at the chosen one, the ring round the search, and the edge of
    /// what a search led to.
    pub mark: Color,
    pub field: Color,
    pub field_edge: Color,
}

impl Tint {
    /// `side` is the ground of the list, which is that of the library's.
    pub(crate) fn new(look: &Look, side: Color, accent: Color) -> Self {
        let (ground, ink) = (look.ground, look.ink);
        if look.edge.is_some() {
            return Self {
                rule: ink,
                name: ink,
                hint: ink,
                symbol: ink,
                chosen: ink,
                on_chosen: ground,
                mark: ink,
                field: ground,
                field_edge: ink,
            };
        }
        let mix = |a: Color, b: Color, share: f32| laid(a, b.alpha(share));
        // A theme's file can call itself dark and not be.
        let pole = end(ground);
        let dark = pole == Color::WHITE;
        // The hue stays, and the contrast rises only as far as it has to.
        let clear = |ink: Color, grounds: &[Color], floor: f32| {
            (0..=100)
                .map(|n| mix(ink, pole, n as f32 / 100.))
                .find(|&ink| grounds.iter().all(|&on| contrast(ink, on) >= floor))
                .unwrap_or(pole)
        };
        let field = mix(ground, ink, if dark { 0.077 } else { 0.055 });
        let field = mix(field, accent, 0.012);
        // On a middling ground even that little would be too much.
        let field = if contrast(pole, field) >= 4.5 {
            field
        } else {
            ground
        };
        let name = clear(ink, &[side, field, mix(side, ink, 0.085)], 7.1);
        let quiet = mix(side, ink, 0.72);
        let deep = mix(ink, accent, 0.55);
        let chosen = (0..=17)
            .rev()
            .map(|n| mix(side, deep, n as f32 / 100.))
            .find(|&on| contrast(on, pole) >= 7.2)
            .unwrap_or(side);
        Self {
            rule: mix(side, ink, 0.08),
            name,
            hint: clear(quiet, &[side, field], 7.),
            symbol: clear(mix(quiet, accent, 0.09), &[side, field, ground], 5.5),
            chosen,
            on_chosen: clear(name, &[chosen], 7.1),
            mark: clear(accent, &[chosen, side, ground, field], 3.2),
            field,
            field_edge: mix(field, ink, 0.06),
        }
    }
}

/// The accent of a cover: the hue of the light it throws, which is the same on
/// a dark ground and on a light one. Without a cover, or with a grey one, grey.
pub(crate) fn of_cover(cover: Option<&Cells>, dark: bool) -> Color {
    let (mut sum, mut weight) = ([0.; 2], 0.);
    for [_, a, b] in cast(cover, Band::plain(true)) {
        let chroma = a.hypot(b);
        sum[0] += a * chroma;
        sum[1] += b * chroma;
        weight += chroma;
    }
    let mean = sum.map(|v| if weight > 0. { v / weight } else { 0. });
    let chroma = mean[0].hypot(mean[1]);
    let gain = if chroma < 0.008 {
        0.
    } else {
        (0.125 / chroma).min(2.2)
    };
    let light = if dark { 0.76 } else { 0.49 };
    Color::from_oklab_mapped([light, mean[0] * gain, mean[1] * gain, 1.])
}

#[cfg(test)]
mod tests {
    use super::super::Theme;
    use super::*;
    use featherplay_store::{Accent, ColourTheme, Settings};

    /// A theme's file can name any surface, or none for the list. What is not
    /// named there is the bar.
    #[test]
    fn a_theme_of_ones_own_never_hides_the_sections() {
        let shades = ["000000", "2e3440", "777777", "d8dee9", "ffffff"];
        for ground in shades {
            for bar in shades {
                for side in [None, Some("000000"), Some("777777"), Some("ffffff")] {
                    for dark in [true, false] {
                        let mut file = format!(
                            "extends = 'nord'\nground = '#{ground}'\nbar = '#{bar}'\ndark = {dark}"
                        );
                        if let Some(side) = side {
                            file.push_str(&format!("\nsidebar = '#{side}'"));
                        }
                        super::super::theme::use_text("own", &file);
                        let settings = Settings {
                            colour_theme: ColourTheme::Custom,
                            custom_theme: Some("own".into()),
                            ..Settings::default()
                        };
                        let theme = Theme::new(&settings, true);
                        let side = theme.sidebar();
                        let t = Tint::new(&Look::new(&theme), side, theme.playback);
                        for (what, ink, on) in [
                            ("name", t.name, side),
                            ("hint", t.hint, side),
                            ("icon", t.symbol, side),
                            ("chosen", t.on_chosen, t.chosen),
                            ("search", t.hint, t.field),
                        ] {
                            let found = contrast(ink, on);
                            assert!(found >= 4.5, "{what} has {found}:1 in {file}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn every_theme_and_accent_can_be_read() {
        for colour_theme in ColourTheme::ALL {
            for dark in [true, false] {
                let settings = Settings {
                    colour_theme,
                    accent: Accent::Red,
                    ..Settings::default()
                };
                let theme = Theme::new(&settings, dark);
                let look = Look::new(&theme);
                for turn in 0..24 {
                    let (b, a) = (turn as f32 * std::f32::consts::TAU / 24.).sin_cos();
                    let light = if theme.dark { 0.76 } else { 0.49 };
                    let accent = Color::from_oklab_mapped([light, a * 0.125, b * 0.125, 1.]);
                    let side = theme.sidebar();
                    let t = Tint::new(&look, side, accent);
                    for (what, ink, on, floor) in [
                        ("name", t.name, side, 7.),
                        ("hint", t.hint, side, 7.),
                        ("icon", t.symbol, side, 5.5),
                        ("chosen", t.on_chosen, t.chosen, 7.),
                        ("search", t.hint, t.field, 7.),
                        ("ring", t.mark, look.ground, 3.),
                    ] {
                        let found = contrast(ink, on);
                        assert!(found >= floor, "{colour_theme:?}: {what} has {found}:1");
                    }
                }
            }
        }
    }
}

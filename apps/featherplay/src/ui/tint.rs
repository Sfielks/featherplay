//! The section list uses the sidebar row. Only the edge of a setting found
//! by search takes its colour from the theme or the playing cover.

use std::sync::Arc;

use rune::Color;

use super::light::{Band, Cells, cast};
use super::look::{Look, laid};
use super::theme::{contrast, end};

/// What they are made from: the ground of the list and of the page, the ink, the
/// accent, and the cover if that decides the accent.
pub(crate) type Of = ([Color; 5], Color, Option<Arc<str>>);

#[derive(Clone, Copy, Debug)]
pub(crate) struct Tint {
    /// Between the groups of the list.
    pub rule: Color,
    /// The names, what stands under them, and the icons.
    pub name: Color,
    pub hint: Color,
    /// The sidebar tone, reduced only if the theme leaves too little contrast.
    pub chosen: Color,
    pub mark: Color,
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
                chosen: ink,
                mark: ink,
            };
        }
        let mix = |a: Color, b: Color, share: f32| laid(a, b.alpha(share));
        // A theme's file can call itself dark and not be.
        let pole = end(ground);
        // The hue stays, and the contrast rises only as far as it has to.
        let clear = |ink: Color, grounds: &[Color], floor: f32| {
            (0..=100)
                .map(|n| mix(ink, pole, n as f32 / 100.))
                .find(|&ink| grounds.iter().all(|&on| contrast(ink, on) >= floor))
                .unwrap_or(pole)
        };
        let chosen = (0..=10)
            .rev()
            .map(|n| look.tone.alpha(look.tone.a * n as f32 / 10.))
            .find(|&tone| contrast(laid(side, tone), pole) >= 7.2)
            .unwrap_or(Color::TRANSPARENT);
        Self {
            rule: mix(side, ink, 0.08),
            name: clear(ink, &[side, laid(side, chosen), mix(side, ink, 0.085)], 7.1),
            hint: clear(look.ink2, &[side], 7.),
            chosen,
            mark: clear(accent, &[ground], 3.2),
        }
    }

    /// Keep the shared row's normal colours whenever the sidebar allows it.
    pub(crate) fn list(&self, mut look: Look) -> Look {
        look.ink = self.name;
        look.ink2 = self.hint;
        look.tone = self.chosen;
        look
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
                        let look = Look::new(&theme);
                        let t = Tint::new(&look, side, theme.playback);
                        let list = t.list(look);
                        let (colors, field) = crate::search::field_colors(&theme, &look, false);
                        for (what, ink, on) in [
                            ("name", t.name, side),
                            ("hint", t.hint, side),
                            ("icon", list.ink2, side),
                            ("chosen", list.ink, laid(side, list.tone)),
                            ("search", colors.text, field),
                            ("search hint", colors.dim, field),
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
                    let list = t.list(look);
                    let chosen = super::super::parts::navigation::lit(&list);
                    let (colors, field) = crate::search::field_colors(&theme, &look, false);
                    for (what, ink, on, floor) in [
                        ("name", t.name, side, 7.),
                        ("hint", t.hint, side, 7.),
                        ("icon", list.ink2, side, 5.5),
                        ("chosen", chosen, laid(side, list.tone), 7.),
                        ("search", colors.text, field, 7.),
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

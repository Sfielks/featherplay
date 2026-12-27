//! What each glass surface makes of the page behind it: one row for each
//! surface and theme. All of them are worked out from the surface's own solid
//! colour, so glass and solid are the same thing with more or less of the page
//! in it, and the page's colours never decide what is written on it.

use rune::{BackdropBlur, Color, ColorMatrix};

use crate::ui::contrast;
use crate::ui::look::{Look, laid};

pub(super) const SIGMA: f32 = 22.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Surface {
    /// The player bar.
    Bar {
        lit: bool,
    },
    /// More and Up next open from the bar. Only Up next takes its tone.
    Panel,
    /// Menus, lists and suggestions, and the bar of picked songs.
    Menu,
    Dialog,
    /// The sidebar over the page.
    Drawer,
}

/// Lightness is OKLab's, against the solid colour.
struct Row {
    /// What black behind it becomes, and in a light theme never less than this.
    floor: f32,
    least: f32,
    /// What white behind it becomes, and in a dark theme never more than this.
    ceiling: f32,
    most: f32,
    /// How much of a colour behind it is kept.
    kept: f32,
}

impl Surface {
    const fn row(self, dark: bool) -> Row {
        let [floor, least, ceiling, most, kept] = match (self, dark) {
            (Self::Bar { .. }, true) => [-0.035, 0., 0.15, 0.36, 0.25],
            (Self::Bar { .. }, false) => [-0.085, 0.86, 0.022, 0.99, 0.2],
            (Self::Panel | Self::Menu, true) => [-0.03, 0., 0.06, 0.35, 0.13],
            (Self::Panel | Self::Menu, false) => [-0.035, 0.92, 0.02, 0.99, 0.09],
            (Self::Dialog, true) => [-0.03, 0., 0.1, 0.36, 0.16],
            (Self::Dialog, false) => [-0.05, 0.92, 0.02, 0.99, 0.08],
            (Self::Drawer, true) => [0., 0., 0.12, 0.29, 0.12],
            (Self::Drawer, false) => [-0.035, 0.92, 0.02, 0.99, 0.05],
        };
        Row {
            floor,
            least,
            ceiling,
            most,
            kept,
        }
    }

    /// What small text on it is written in.
    pub(crate) fn inks(self, look: &Look) -> [Color; 2] {
        match self {
            Self::Bar { .. } => [look.light.ink, look.light.ink2],
            _ => [look.ink, look.ink2],
        }
    }

    /// Its glass, for its solid colour.
    pub(crate) fn glass(self, look: &Look, dark: bool, solid: Color, tint: f32) -> Glass {
        let row = self.row(dark);
        let inks = self.inks(look);
        // The tint can change between views. Leave enough room for every
        // cover without changing the amount of glass during a skip.
        let hardest = if tint > 0. && self == Self::Panel {
            look.panel(look.light.hardest)
        } else {
            look.light.hardest
        };
        let make = |k| Glass::new(&row, solid, k).under(solid, tint);
        // A theme's own colours may leave less room between surface and ink.
        // Then less of the page comes through, down to none of it.
        (0..=8)
            .rev()
            .map(|k| make(k as f32 / 8.))
            .find(|glass| {
                BEHIND.iter().all(|&behind| {
                    let mut ground = glass.over(behind);
                    if tint > 0. {
                        ground = laid(ground, hardest.alpha(tint));
                    }
                    inks.iter().all(|&ink| contrast(ink, ground) >= 4.5)
                })
            })
            .unwrap_or_else(|| make(0.))
    }
}

/// How solid a window of its own is over the desktop's material, which has a
/// blur already and takes no matrix. Desktop lyrics lie on whatever is there.
pub(crate) const fn window(lyrics: bool, dark: bool) -> f32 {
    match (lyrics, dark) {
        (true, _) => 0.96,
        (false, true) => 0.94,
        (false, false) => 0.955,
    }
}

/// The pages that are hardest on what lies over them.
pub(crate) const BEHIND: [Color; 5] = [
    Color::WHITE,
    Color::BLACK,
    full(1., 0., 0.),
    full(0., 1., 1.),
    full(1., 1., 0.),
];

const fn full(r: f32, g: f32, b: f32) -> Color {
    Color { r, g, b, a: 1. }
}

/// The blurred page to the colour that is drawn, channel by channel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Glass([[f32; 5]; 3]);

const LIGHTNESS: [f32; 3] = [0.2126, 0.7152, 0.0722];

impl Glass {
    /// `share` of what the row lets through.
    fn new(row: &Row, solid: Color, share: f32) -> Self {
        let [l, a, b, _] = solid.to_oklab();
        let at = |l: f32| Color::from_oklab_mapped([l.clamp(0., 1.), a, b, 1.]).premul_srgb(1.);
        let floor = at((l + row.floor * share).max(row.least).min(l));
        let ceiling = at((l + row.ceiling * share).min(row.most).max(l));
        let kept = row.kept * share;
        Self(std::array::from_fn(|i| {
            let mut out = [0.; 5];
            for (j, weight) in LIGHTNESS.into_iter().enumerate() {
                let own = if i == j { 1. } else { 0. };
                out[j] = weight * (ceiling[i] - floor[i]) + kept * (own - weight);
            }
            out[4] = floor[i];
            out
        }))
    }

    /// The live layer will supply `tint` of the colour. Take that much of
    /// the theme's base out of the matrix, keeping the page's contribution.
    /// In sRGB, result = tint * base + (1 - tint) * backdrop.
    fn under(mut self, base: Color, tint: f32) -> Self {
        if tint > 0. {
            for (row, channel) in self.0.iter_mut().zip(base.premul_srgb(1.)) {
                row[4] -= channel * tint;
                for value in &mut *row {
                    *value /= 1. - tint;
                }
                // Fit black through white into the range the blur can draw.
                // Clipping after the matrix turns pale pages into flat white.
                let span = row[0] + row[1] + row[2];
                row[4] = row[4].clamp(0., (1. - span).max(0.));
            }
        }
        self
    }

    pub(super) fn blur(self) -> BackdropBlur {
        let [r, g, b] = self.0;
        let rows = [r, g, b, [0., 0., 0., 1., 0.]];
        BackdropBlur::new(SIGMA).color_matrix(ColorMatrix::from_rows(rows))
    }

    /// What it shows over a page of one colour.
    pub(crate) fn over(self, behind: Color) -> Color {
        let c = behind.premul_srgb(1.);
        let [r, g, b] = self.0.map(|row| {
            let sum = row[0] * c[0] + row[1] * c[1] + row[2] * c[2] + row[4];
            (sum.clamp(0., 1.) * 255.).round() as u8
        });
        Color::srgb_u8(r, g, b)
    }
}

/// Words can be read on every surface, over whatever lies behind it. This is
/// the one check of that: it works from the same rows that are drawn.
#[cfg(test)]
#[test]
fn small_text_can_be_read_on_every_surface_over_any_page() {
    use crate::ui::Theme;
    use featherplay_store::Settings;

    let mut wrong = Vec::new();
    for dark in [true, false] {
        let theme = Theme::new(&Settings::default(), dark);
        let look = Look::new(&theme);
        let band = look.light.band.expect("no light");
        let raised = theme.raised;
        for (surface, base, tint, hardest) in [
            (
                Surface::Bar { lit: true },
                look.bar,
                super::LIGHT,
                band.hardest(),
            ),
            (
                Surface::Panel,
                look.panel(look.bar),
                super::PANEL,
                look.panel(band.hardest()),
            ),
        ] {
            let glass = surface.glass(&look, dark, base, tint);
            for solid in [base, hardest] {
                for behind in BEHIND {
                    let ground = laid(glass.over(behind), solid.alpha(tint));
                    for ink in surface.inks(&look) {
                        assert!(
                            contrast(ink, ground) >= 4.5,
                            "{surface:?}, dark {dark}, {ground:?}"
                        );
                    }
                }
            }
        }
        for (surface, solids) in [
            (Surface::Bar { lit: true }, vec![look.bar, band.hardest()]),
            (Surface::Panel, vec![look.float, look.panel(band.hardest())]),
            (Surface::Menu, vec![look.float, raised, theme.panel]),
            (Surface::Dialog, vec![look.dialog, look.float, raised]),
            (Surface::Drawer, vec![theme.sidebar()]),
        ] {
            for solid in solids {
                let glass = surface.glass(&look, dark, solid, 0.);
                let shut = Glass::new(&surface.row(dark), solid, 0.);
                if glass == shut {
                    wrong.push(format!("{surface:?}, dark {dark}, {solid:?}: no glass"));
                }
                for behind in BEHIND {
                    for ink in surface.inks(&look) {
                        let found = contrast(ink, glass.over(behind));
                        if found < 4.5 {
                            wrong.push(format!(
                                "{surface:?}, dark {dark}, {solid:?} over {behind:?}: {found:.2}"
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

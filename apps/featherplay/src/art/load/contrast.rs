//! Small, opaque sleeves with a print, a second colour or no colour at all.
use super::{accent, dominant};
use crate::controls;
use crate::ui::{
    self, Theme, contrast, light,
    look::{Look, laid},
    parts::cover,
};
use featherplay_store::{Accent, ColourTheme, Settings};
use image::{Rgba, RgbaImage};
use rune::Color;

// One turn in 15 degree steps, then fluorescent, pale, mixed and neutral covers.
const COLOURS: [u32; 35] = [
    0xf72323, 0xf75823, 0xf78d23, 0xf7c223, 0xf7f723, 0xc2f723, 0x8df723, 0x58f723, 0x23f723,
    0x23f758, 0x23f78d, 0x23f7c2, 0x23f7f7, 0x23c2f7, 0x238df7, 0x2358f7, 0x2323f7, 0x5823f7,
    0x8d23f7, 0xc223f7, 0xf723f7, 0xf723c2, 0xf7238d, 0xf72358, 0xfaff00, 0xcaff00, 0x772fff,
    0x005aff, 0xe7efef, 0xeeeeee, 0xff5842, 0xffed00, 0xffffff, 0x080808, 0xffe1ed,
];

pub(super) fn sleeve(i: usize) -> RgbaImage {
    let base = COLOURS[i];
    RgbaImage::from_fn(48, 48, |x, y| {
        let (u, v) = (x as f32, y as f32);
        let radius = (u - 24.).hypot(v - 24.);
        let ink = if i == 29 { 0x121212 } else { 0x0e0d12 };
        let rgb = match i {
            32.. => base,
            28 if x + y >= 58 => 0xe0eded,
            28 => base,
            29..=31 if u > 19. + 8. * (v / 9.).sin() => [0x151515, 0x004de5, 0x7426f2][i - 29],
            24 if radius < 16. && (x + 2 * y) % 7 < 2 || y == 44 && x < 17 => ink,
            24 if radius < 18. => 0xeeee00,
            24 => base,
            _ => match i % 4 {
                0 if radius < 19. && (x + y) % 11 < 4 => ink,
                1 if radius < 16. && (u - 30.).hypot(v - 20.) > 13. || y == 39 => ink,
                2 if (7..42).contains(&x)
                    && (7..42).contains(&y)
                    && (u + (v / 7.).sin() * 7.).rem_euclid(8.) < 3. =>
                {
                    ink
                }
                3 if radius < 9. => 0xf2f2f2,
                3 if y > 24 && (v - 3. * (u / 6.).sin()) % 6. < 2. => ink,
                _ => base,
            },
        };
        let [_, r, g, b] = rgb.to_be_bytes();
        Rgba([r, g, b, 255])
    })
}

#[test]
fn contrast_on_the_cover_after_selection_and_hover() {
    ui::use_text(
        "plum",
        "extends='default-dark'\nground='#41304b'\nbar='#473753'\ncard='#50425c'\ntext1='#f6eaff'\ntext2='#b299c3'\nink='#ffffff'\naccent='#e9a3e6'",
    );
    let mut failures = std::collections::BTreeMap::new();
    let mut cases = 0;
    for i in 0..COLOURS.len() {
        let image = sleeve(i);
        let cells = crate::art::field::cells(&image);
        let main = dominant(&image);
        let average = Color::srgb(accent(&image).unwrap());
        for colour_theme in ColourTheme::ALL.into_iter().chain([ColourTheme::Custom]) {
            for own in [true, false] {
                if !own && colour_theme.high_contrast() {
                    continue;
                }
                let settings = Settings {
                    colour_theme,
                    theme_accent: own,
                    accent: Accent::Cover,
                    custom_theme: Some("plum".into()),
                    ..Settings::default()
                };
                let theme = Theme::new(&settings, own);
                assert!(theme.themed || colour_theme == ColourTheme::Default);
                let source = if theme.themed { average } else { main };
                let theme = theme.with_cover(&settings, source);
                let look = Look::new(&theme);
                let lit = look.light;
                let field = lit
                    .band
                    .map(|band| cover::bar_field(&light::bar(&cells, band), band.dark(), (128, 8)));
                let bar = field.as_ref().map_or(look.bar, |f| {
                    let mean = |i: usize| f.iter().map(|p| p[i]).sum::<f32>() / f.len() as f32;
                    Color::from_oklab_mapped([mean(0), mean(1), mean(2), 1.])
                });
                let point = |x: usize, y: usize| {
                    field.as_ref().map_or(bar, |f| {
                        let [l, a, b] = f[y * 128 + x];
                        Color::from_oklab_mapped([l, a, b, 1.])
                    })
                };
                let panel = look.panel(bar);
                let mut check = |what: &'static str, ink, ground, min| {
                    let ratio = contrast(ink, ground);
                    if ratio < min {
                        failures
                            .entry(what)
                            .or_insert((colour_theme, own, i, ratio));
                    }
                };
                check(
                    "selected playing title",
                    look.accent,
                    laid(look.ground, look.tone),
                    4.5,
                );
                check("empty queue", look.ink2, panel, 4.5);
                for fill in [look.tone, look.tone_hover] {
                    let row = laid(panel, fill);
                    check("queue title", lit.ink, row, 4.5);
                    check("artist and duration", lit.ink2.mix(lit.ink, 0.5), row, 4.5);
                    check("autoplay and retry", look.ink, row, 4.5);
                }
                for x in 44..84 {
                    let bg = point(x, 6);
                    check("seek rail", laid(bg, lit.seek), bg, 3.);
                }
                let order =
                    controls::order::ink(controls::own(&cells, theme.dark), theme.dark, lit.order);
                for x in [53, 74] {
                    let bg = point(x, 2);
                    if look.edge.is_some() {
                        for fill in [look.tone, look.tone_hover] {
                            check("active order", lit.ink, laid(bg, fill), 3.);
                        }
                    } else {
                        let ink = order;
                        for ground in [bg, laid(bg, look.hover)] {
                            check(
                                "active order",
                                ink,
                                laid(ground, ink.alpha(controls::order::DISC)),
                                3.,
                            );
                        }
                    }
                }
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 35 * 18);
    assert!(
        failures.is_empty(),
        "first failure per role (theme, own, sleeve, ratio): {failures:?}"
    );
}

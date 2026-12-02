//! The colour themes (Settings › Window › Theme, `ColourTheme`): palettes that set every colour
//! the window shows (`Theme.palette`, a `ThemePalette` in `ui/theme.slint`), each light or dark with it. The
//! default theme is the app's own greys and has no palette here.
//!
//! The colours are each theme's own published palette, mapped onto the window's surfaces as
//! the default greys are: the sidebar a step darker than the page, the bar and panels a step
//! lighter, raised cards, menus and the toast lighter again (on light, the reverse where the
//! palette has room). Three text levels from the palette's text colours, and the overlays in
//! its text colour (`ink`), so hover and selection take its tint. The tests hold each to the
//! window's floors: every text level and the accent AA (4.5:1) on every surface.

use featherplay_store::ColourTheme;
use slint::{Color, ComponentHandle};

use crate::ui::{AppWindow, Theme, ThemePalette};

/// A palette's colours as `0xRRGGBB`, in `ThemePalette`'s order.
#[derive(Clone, Copy, Debug)]
pub struct Def {
    pub dark: bool,
    pub ground: u32,
    pub sidebar: u32,
    pub bar: u32,
    pub card: u32,
    pub menu: u32,
    pub toast: u32,
    pub field: u32,
    pub cover_empty: u32,
    pub text1: u32,
    pub text2: u32,
    pub text3: u32,
    pub solid: u32,
    pub on_solid: u32,
    pub ink: u32,
    pub accent: u32,
    pub scope: [u32; 3],
    pub error: u32,
    pub ok: u32,
}

/// Catppuccin's four flavours (catppuccin.com/palette): the page on Mantle, the sidebar on
/// Crust, the bar and panels on Base, cards, fields and the toast on Surface 0; Latte, the
/// light one, the other way round. The accent is Mauve; the visualizer sweeps Mauve, Pink,
/// Blue. Where a colour misses AA it moves the least it can: Frappé's raised surfaces sit a
/// little below Surface 0 and its error is Maroon, and Latte's Mauve is a shade deeper as
/// text (the visualizer keeps the published one).
const MOCHA: Def = Def {
    dark: true,
    ground: 0x181825,
    sidebar: 0x11111B,
    bar: 0x1E1E2E,
    card: 0x313244,
    menu: 0x313244,
    toast: 0x313244,
    field: 0x313244,
    cover_empty: 0x45475A,
    text1: 0xCDD6F4,
    text2: 0xBAC2DE,
    text3: 0xA6ADC8,
    solid: 0xCDD6F4,
    on_solid: 0x11111B,
    ink: 0xCDD6F4,
    accent: 0xCBA6F7,
    scope: [0xCBA6F7, 0xF5C2E7, 0x89B4FA],
    error: 0xF38BA8,
    ok: 0xA6E3A1,
};

const MACCHIATO: Def = Def {
    dark: true,
    ground: 0x1E2030,
    sidebar: 0x181926,
    bar: 0x24273A,
    card: 0x363A4F,
    menu: 0x363A4F,
    toast: 0x363A4F,
    field: 0x363A4F,
    cover_empty: 0x494D64,
    text1: 0xCAD3F5,
    text2: 0xB8C0E0,
    text3: 0xA5ADCB,
    solid: 0xCAD3F5,
    on_solid: 0x181926,
    ink: 0xCAD3F5,
    accent: 0xC6A0F6,
    scope: [0xC6A0F6, 0xF5BDE6, 0x8AADF4],
    error: 0xED8796,
    ok: 0xA6DA95,
};

const FRAPPE: Def = Def {
    dark: true,
    ground: 0x292C3C,
    sidebar: 0x232634,
    bar: 0x303446,
    card: 0x383C50,
    menu: 0x383C50,
    toast: 0x383C50,
    field: 0x383C50,
    cover_empty: 0x51576D,
    text1: 0xC6D0F5,
    text2: 0xB5BFE2,
    text3: 0xA5ADCE,
    solid: 0xC6D0F5,
    on_solid: 0x232634,
    ink: 0xC6D0F5,
    accent: 0xCA9EE6,
    scope: [0xCA9EE6, 0xF4B8E4, 0x8CAAEE],
    error: 0xEA999C,
    ok: 0xA6D189,
};

const LATTE: Def = Def {
    dark: false,
    ground: 0xEFF1F5,
    sidebar: 0xE6E9EF,
    bar: 0xE6E9EF,
    card: 0xDCE0E8,
    menu: 0xEFF1F5,
    toast: 0xEFF1F5,
    field: 0xDCE0E8,
    cover_empty: 0xCCD0DA,
    text1: 0x4C4F69,
    text2: 0x5C5F77,
    text3: 0x5C5F77,
    solid: 0x4C4F69,
    on_solid: 0xEFF1F5,
    ink: 0x4C4F69,
    accent: 0x7C3DD4,
    scope: [0x8839EF, 0xEA76CB, 0x1E66F5],
    error: 0xD20F39,
    ok: 0x40A02B,
};

/// Dracula (draculatheme.com/spec): Background for the page, its darker shade for the sidebar,
/// cards between Background and Current Line (Purple misses AA on Current Line itself); the
/// text levels the Foreground over the Background, and Red lightened for errors. Purple, and
/// the visualizer Purple, Pink, Cyan.
const DRACULA: Def = Def {
    dark: true,
    ground: 0x282A36,
    sidebar: 0x21222C,
    bar: 0x2F3141,
    card: 0x393B4C,
    menu: 0x343746,
    toast: 0x343746,
    field: 0x343746,
    cover_empty: 0x44475A,
    text1: 0xF8F8F2,
    text2: 0xCACBC8,
    text3: 0xB4B6BB,
    solid: 0xF8F8F2,
    on_solid: 0x21222C,
    ink: 0xF8F8F2,
    accent: 0xBD93F9,
    scope: [0xBD93F9, 0xFF79C6, 0x8BE9FD],
    error: 0xFF8585,
    ok: 0x50FA7B,
};

/// Nord (nordtheme.com/docs/colors-and-palettes): Polar Night for the surfaces, Snow Storm for
/// the text, Frost for the accent; the visualizer from Frost to Aurora's purple.
const NORD: Def = Def {
    dark: true,
    ground: 0x2E3440,
    sidebar: 0x292E39,
    bar: 0x3B4252,
    card: 0x3E4657,
    menu: 0x3B4252,
    toast: 0x3B4252,
    field: 0x3B4252,
    cover_empty: 0x4C566A,
    text1: 0xECEFF4,
    text2: 0xE5E9F0,
    text3: 0xD8DEE9,
    solid: 0xECEFF4,
    on_solid: 0x2E3440,
    ink: 0xECEFF4,
    accent: 0x88C0D0,
    scope: [0x88C0D0, 0x81A1C1, 0xB48EAD],
    error: 0xE5A0A6,
    ok: 0xA3BE8C,
};

/// Gruvbox (github.com/morhetz/gruvbox): bg0 for the page, bg0_h for the sidebar, bg0_s and
/// bg1 above it; fg, fg2 and fg3 for the text. Orange, and the visualizer Orange, Yellow,
/// Green.
const GRUVBOX_DARK: Def = Def {
    dark: true,
    ground: 0x282828,
    sidebar: 0x1D2021,
    bar: 0x32302F,
    card: 0x3C3836,
    menu: 0x32302F,
    toast: 0x32302F,
    field: 0x3C3836,
    cover_empty: 0x504945,
    text1: 0xEBDBB2,
    text2: 0xD5C4A1,
    text3: 0xBDAE93,
    solid: 0xEBDBB2,
    on_solid: 0x1D2021,
    ink: 0xEBDBB2,
    accent: 0xFE8019,
    scope: [0xFE8019, 0xFABD2F, 0xB8BB26],
    error: 0xFC7F6E,
    ok: 0xB8BB26,
};

/// Gruvbox's light mode: its faded colours, as its light theme uses them, the orange a shade
/// deeper as text (the visualizer keeps the published one).
const GRUVBOX_LIGHT: Def = Def {
    dark: false,
    ground: 0xFBF1C7,
    sidebar: 0xF2E5BC,
    bar: 0xF2E5BC,
    card: 0xEBDBB2,
    menu: 0xF9F5D7,
    toast: 0xF9F5D7,
    field: 0xEBDBB2,
    cover_empty: 0xD5C4A1,
    text1: 0x3C3836,
    text2: 0x504945,
    text3: 0x504945,
    solid: 0x3C3836,
    on_solid: 0xFBF1C7,
    ink: 0x3C3836,
    accent: 0xA93A06,
    scope: [0xAF3A03, 0xB57614, 0x79740E],
    error: 0x9D0006,
    ok: 0x79740E,
};

/// The palette of `theme`; none for the default greys.
pub fn def(theme: ColourTheme) -> Option<&'static Def> {
    Some(match theme {
        ColourTheme::Default => return None,
        ColourTheme::CatppuccinMocha => &MOCHA,
        ColourTheme::CatppuccinMacchiato => &MACCHIATO,
        ColourTheme::CatppuccinFrappe => &FRAPPE,
        ColourTheme::CatppuccinLatte => &LATTE,
        ColourTheme::Dracula => &DRACULA,
        ColourTheme::Nord => &NORD,
        ColourTheme::GruvboxDark => &GRUVBOX_DARK,
        ColourTheme::GruvboxLight => &GRUVBOX_LIGHT,
    })
}

/// `theme` as `--snapshot --palette` names it: the settings file's name for it.
pub fn key(theme: ColourTheme) -> &'static str {
    match theme {
        ColourTheme::Default => "default",
        ColourTheme::CatppuccinMocha => "catppuccin-mocha",
        ColourTheme::CatppuccinMacchiato => "catppuccin-macchiato",
        ColourTheme::CatppuccinFrappe => "catppuccin-frappe",
        ColourTheme::CatppuccinLatte => "catppuccin-latte",
        ColourTheme::Dracula => "dracula",
        ColourTheme::Nord => "nord",
        ColourTheme::GruvboxDark => "gruvbox-dark",
        ColourTheme::GruvboxLight => "gruvbox-light",
    }
}

/// The name Settings shows for `theme`.
pub fn name(theme: ColourTheme) -> &'static str {
    match theme {
        ColourTheme::Default => "Default",
        ColourTheme::CatppuccinMocha => "Catppuccin Mocha",
        ColourTheme::CatppuccinMacchiato => "Catppuccin Macchiato",
        ColourTheme::CatppuccinFrappe => "Catppuccin Frappé",
        ColourTheme::CatppuccinLatte => "Catppuccin Latte",
        ColourTheme::Dracula => "Dracula",
        ColourTheme::Nord => "Nord",
        ColourTheme::GruvboxDark => "Gruvbox Dark",
        ColourTheme::GruvboxLight => "Gruvbox Light",
    }
}

/// Puts `theme`'s palette on the window, or takes it off for the default greys. A palette
/// brings its own light or dark; the default leaves the Appearance setting's (the caller
/// applies it).
pub fn apply(ui: &AppWindow, theme: ColourTheme) {
    let t = ui.global::<Theme>();
    let Some(d) = def(theme) else {
        t.set_themed(false);
        return;
    };
    t.set_palette(palette(d));
    t.set_themed(true);
}

/// Whether `theme` is a light palette; none for the default, which follows Appearance.
pub fn dark(theme: ColourTheme) -> Option<bool> {
    def(theme).map(|d| d.dark)
}

fn palette(d: &Def) -> ThemePalette {
    let c = |hex: u32| Color::from_rgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
    ThemePalette {
        dark: d.dark,
        ground: c(d.ground),
        sidebar: c(d.sidebar),
        bar: c(d.bar),
        card: c(d.card),
        menu: c(d.menu),
        toast: c(d.toast),
        field: c(d.field),
        cover_empty: c(d.cover_empty),
        text1: c(d.text1),
        text2: c(d.text2),
        text3: c(d.text3),
        solid: c(d.solid),
        on_solid: c(d.on_solid),
        ink: c(d.ink),
        accent: c(d.accent),
        scope_low: c(d.scope[0]),
        scope_mid: c(d.scope[1]),
        scope_high: c(d.scope[2]),
        error: c(d.error),
        ok: c(d.ok),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::follow::colour::{Rgb, contrast};

    fn rgb(hex: u32) -> Rgb {
        [(hex >> 16) & 0xFF, (hex >> 8) & 0xFF, hex & 0xFF].map(|v| v as f32 / 255.0)
    }

    /// Every surface text and marks sit on.
    fn surfaces(d: &Def) -> [(&'static str, u32); 7] {
        [
            ("ground", d.ground),
            ("sidebar", d.sidebar),
            ("bar", d.bar),
            ("card", d.card),
            ("menu", d.menu),
            ("toast", d.toast),
            ("field", d.field),
        ]
    }

    #[test]
    fn the_snapshot_keys_are_the_settings_files_names() {
        for theme in ColourTheme::ALL {
            let toml =
                toml::to_string(&std::collections::BTreeMap::from([("t", theme)])).expect("toml");
            assert_eq!(toml.trim(), format!("t = \"{}\"", key(theme)));
        }
    }

    #[test]
    fn every_theme_but_the_default_has_a_palette_and_a_name() {
        for theme in ColourTheme::ALL {
            assert_eq!(def(theme).is_some(), theme != ColourTheme::Default);
            assert!(!name(theme).is_empty());
        }
    }

    #[test]
    fn every_text_level_and_the_accent_are_aa_on_every_surface() {
        for theme in ColourTheme::ALL {
            let Some(d) = def(theme) else { continue };
            for (surface, bg) in surfaces(d) {
                for (what, fg) in [
                    ("text1", d.text1),
                    ("text2", d.text2),
                    ("text3", d.text3),
                    ("accent", d.accent),
                ] {
                    let ratio = contrast(rgb(fg), rgb(bg));
                    assert!(ratio >= 4.5, "{theme:?}: {what} on {surface}: {ratio:.2}");
                }
            }
            let on = contrast(rgb(d.on_solid), rgb(d.solid));
            assert!(on >= 4.5, "{theme:?}: on-solid: {on:.2}");
            let error = contrast(rgb(d.error), rgb(d.toast));
            assert!(error >= 4.5, "{theme:?}: error on the toast: {error:.2}");
        }
    }

    #[test]
    fn a_light_palette_is_light_and_a_dark_one_dark() {
        use crate::follow::colour::luminance;
        for theme in ColourTheme::ALL {
            let Some(d) = def(theme) else { continue };
            let light = luminance(rgb(d.ground)) > 0.5;
            assert_eq!(light, !d.dark, "{theme:?}");
        }
    }
}

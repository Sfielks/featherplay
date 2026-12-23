//! Source colours in sRGB, using the same slots as the user's theme files.

use featherplay_store::ColourTheme;

#[derive(Clone, Copy, Debug)]
pub(super) struct Palette {
    pub dark: bool,
    pub bg: u32,
    pub panel: u32,
    pub raised: u32,
    pub text: u32,
    pub dim: u32,
    pub solid: u32,
    pub on_solid: u32,
    pub ink: u32,
    pub accent: u32,
    pub danger: u32,
    pub ok: u32,
    pub own: Own,
}

/// What a theme file can set besides. Where it does not, and in the themes that
/// are built in, these follow from the others.
#[derive(Clone, Copy, Debug)]
pub(super) struct Own {
    pub sidebar: Option<u32>,
    pub menu: Option<u32>,
    pub toast: Option<u32>,
    pub field: Option<u32>,
    pub cover: Option<u32>,
    pub text3: Option<u32>,
}

impl Own {
    const NONE: Self = Self {
        sidebar: None,
        menu: None,
        toast: None,
        field: None,
        cover: None,
        text3: None,
    };
}

pub(super) fn default(dark: bool) -> Palette {
    if dark { DEFAULT_DARK } else { DEFAULT_LIGHT }
}

pub(super) fn built_in(theme: ColourTheme) -> Option<Palette> {
    Some(match theme {
        ColourTheme::Default | ColourTheme::Custom => return None,
        ColourTheme::CatppuccinMocha => MOCHA,
        ColourTheme::CatppuccinLatte => LATTE,
        ColourTheme::Dracula => DRACULA,
        ColourTheme::Nord => NORD,
        ColourTheme::GruvboxDark => GRUVBOX_DARK,
        ColourTheme::GruvboxLight => GRUVBOX_LIGHT,
        ColourTheme::HighContrastDark => HIGH_CONTRAST_DARK,
        ColourTheme::HighContrastLight => HIGH_CONTRAST_LIGHT,
    })
}

pub(super) fn base(key: &str) -> Option<Palette> {
    let (_, base) = BASES.iter().find(|(name, _)| *name == key)?;
    Some(*base)
}

/// What a theme file can start from.
pub(super) const BASES: [(&str, Palette); 10] = [
    ("catppuccin-mocha", MOCHA),
    ("catppuccin-latte", LATTE),
    ("dracula", DRACULA),
    ("nord", NORD),
    ("gruvbox-dark", GRUVBOX_DARK),
    ("gruvbox-light", GRUVBOX_LIGHT),
    ("high-contrast-dark", HIGH_CONTRAST_DARK),
    ("high-contrast-light", HIGH_CONTRAST_LIGHT),
    ("default-dark", DEFAULT_DARK),
    ("default-light", DEFAULT_LIGHT),
];

const MOCHA: Palette = Palette {
    dark: true,
    bg: 0x181825,
    panel: 0x1E1E2E,
    raised: 0x282839,
    text: 0xCDD6F4,
    dim: 0xBAC2DE,
    solid: 0xCDD6F4,
    on_solid: 0x11111B,
    ink: 0xCDD6F4,
    accent: 0xCBA6F7,
    danger: 0xF38BA8,
    ok: 0xA6E3A1,
    own: Own::NONE,
};

const LATTE: Palette = Palette {
    dark: false,
    bg: 0xEFF1F5,
    panel: 0xE6E9EF,
    raised: 0xDCE0E8,
    text: 0x4C4F69,
    dim: 0x5C5F77,
    solid: 0x4C4F69,
    on_solid: 0xEFF1F5,
    ink: 0x4C4F69,
    accent: 0x7C3DD4,
    danger: 0xD20F39,
    ok: 0x40A02B,
    own: Own::NONE,
};

const DRACULA: Palette = Palette {
    dark: true,
    bg: 0x282A36,
    panel: 0x2F3141,
    raised: 0x393B4C,
    text: 0xF8F8F2,
    dim: 0xCACBC8,
    solid: 0xF8F8F2,
    on_solid: 0x21222C,
    ink: 0xF8F8F2,
    accent: 0xBD93F9,
    danger: 0xFF8585,
    ok: 0x50FA7B,
    own: Own::NONE,
};

const NORD: Palette = Palette {
    dark: true,
    bg: 0x2E3440,
    panel: 0x3B4252,
    raised: 0x3E4657,
    text: 0xECEFF4,
    dim: 0xD8DEE9,
    solid: 0xECEFF4,
    on_solid: 0x2E3440,
    ink: 0xECEFF4,
    accent: 0x88C0D0,
    danger: 0xE6A2A8,
    ok: 0xA3BE8C,
    own: Own::NONE,
};

const GRUVBOX_DARK: Palette = Palette {
    dark: true,
    bg: 0x282828,
    panel: 0x32302F,
    raised: 0x3C3836,
    text: 0xEBDBB2,
    dim: 0xD5C4A1,
    solid: 0xEBDBB2,
    on_solid: 0x1D2021,
    ink: 0xEBDBB2,
    accent: 0xFE8019,
    danger: 0xFC7F6E,
    ok: 0xB8BB26,
    own: Own::NONE,
};

const GRUVBOX_LIGHT: Palette = Palette {
    dark: false,
    bg: 0xFBF1C7,
    panel: 0xF2E5BC,
    raised: 0xEBDBB2,
    text: 0x3C3836,
    dim: 0x504945,
    solid: 0x3C3836,
    on_solid: 0xFBF1C7,
    ink: 0x3C3836,
    accent: 0xA93A06,
    danger: 0x9D0006,
    ok: 0x79740E,
    own: Own::NONE,
};

const DEFAULT_DARK: Palette = Palette {
    dark: true,
    bg: 0x0F0F0F,
    panel: 0x181818,
    raised: 0x212121,
    text: 0xFFFFFF,
    dim: 0xAAAAAA,
    solid: 0xFFFFFF,
    on_solid: 0x0F0F0F,
    ink: 0xFFFFFF,
    accent: 0xFF3B55,
    danger: 0xFF99A4,
    ok: 0x30D158,
    own: Own::NONE,
};

const DEFAULT_LIGHT: Palette = Palette {
    dark: false,
    bg: 0xFFFFFF,
    panel: 0xF7F7F7,
    raised: 0xF2F2F2,
    text: 0x0F0F0F,
    dim: 0x606060,
    solid: 0x0F0F0F,
    on_solid: 0xFFFFFF,
    ink: 0x000000,
    accent: 0xCC1036,
    danger: 0xC42B1C,
    ok: 0x248A3D,
    own: Own::NONE,
};

const HIGH_CONTRAST_DARK: Palette = Palette {
    dark: true,
    bg: 0x000000,
    panel: 0x0A0A0A,
    raised: 0x141414,
    text: 0xFFFFFF,
    dim: 0xF0F0F0,
    solid: 0xFFFFFF,
    on_solid: 0x000000,
    ink: 0xFFFFFF,
    accent: 0xFFD60A,
    danger: 0xFF8A8A,
    ok: 0x6EE7A0,
    own: Own::NONE,
};

const HIGH_CONTRAST_LIGHT: Palette = Palette {
    dark: false,
    bg: 0xFFFFFF,
    panel: 0xFFFFFF,
    raised: 0xF0F0F0,
    text: 0x000000,
    dim: 0x141414,
    solid: 0x000000,
    on_solid: 0xFFFFFF,
    ink: 0x000000,
    accent: 0x0035B3,
    danger: 0xA0001C,
    ok: 0x0B5E28,
    own: Own::NONE,
};

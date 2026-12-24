//! The measures and type of the design. Colours are in `look`, what depends on
//! the width of the window in `size`, movement in `motion`. Lyrics have their
//! own type and movement, with the lyrics.
#![allow(dead_code, reason = "the screens take these as they are rebuilt")]

use rune::{El, Family, Shadow, TextStyle};

use super::{font, look::Look};

/// Distances, in steps of 4 but for the two that set the page's rhythm.
pub(crate) mod space {
    pub(crate) const STEP: f32 = 4.;
    /// Between groups, and inside one.
    pub(crate) const GROUP: f32 = 34.;
    pub(crate) const INSIDE: f32 = 13.;
    /// How far a row's ground, and a tab's, reaches past the page's text.
    pub(crate) const ROW_REACH: f32 = 10.;
    pub(crate) const TAB_REACH: f32 = 12.;
    /// Between cards, across and down.
    pub(crate) const CARDS: (f32, f32) = (16., 18.);
    /// A dialog and a menu keep this from the window's edges.
    pub(crate) const EDGE: f32 = 20.;
}

/// Heights of the parts that are built once.
pub(crate) mod height {
    pub(crate) const SONG: f32 = 56.;
    /// A song on an album: its number stands where the cover would.
    pub(crate) const ALBUM_SONG: f32 = 48.;
    pub(crate) const SETTING: f32 = 68.;
    /// A setting that hangs under another one's switch.
    pub(crate) const DEPENDENT: f32 = 60.;
    pub(crate) const SIDEBAR: f32 = 40.;
    pub(crate) const MENU: f32 = 38.;
    /// A tab, a chip, or a value that opens a list.
    pub(crate) const TAB: f32 = 32.;
    pub(crate) const FIELD: f32 = 30.;
    /// A few answers side by side, a value and the buttons of a setting.
    pub(crate) const ANSWER: f32 = 30.;
    /// The head of a list, which stays at the top.
    pub(crate) const LIST_HEAD: f32 = 52.;
    /// The words under a card.
    pub(crate) const CARD_TEXT: f32 = 52.;
    pub(crate) const SWITCH: (f32, f32) = (42., 24.);
}

/// Fixed widths, and the sides of covers.
pub(crate) mod width {
    pub(crate) const ROW_COVER: f32 = 40.;
    pub(crate) const SHELF_COVER: f32 = 136.;
    pub(crate) const SHELF_VIDEO: f32 = 208.;
    pub(crate) const DIALOG: f32 = 440.;
    pub(crate) const SHORTCUTS: f32 = 720.;
    pub(crate) const NOTICE: f32 = 388.;
    /// A tip goes on to a second line from here.
    pub(crate) const TIP: f32 = 380.;
}

pub(crate) mod radius {
    pub(crate) const SURFACE: f32 = 14.;
    /// A row under the pointer, chosen or picked up.
    pub(crate) const ROW: f32 = 10.;
    pub(crate) const FIELD: f32 = 8.;
    /// Mini, and other windows of their own.
    pub(crate) const WINDOW: f32 = 12.;

    /// The cover in the player bar.
    pub(crate) const BAR_COVER: f32 = 6.;

    /// Controls are fully round.
    pub(crate) fn control(height: f32) -> f32 {
        height * 0.5
    }

    /// Goes by the cover's own side, so its corners shrink with it.
    pub(crate) fn cover(side: f32) -> f32 {
        (side * 0.035).max(3.)
    }
}

/// What a text is for. The type follows from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Type {
    PageTitle,
    /// The name of a collection below 1040, and one too long for that.
    SmallTitle,
    LongTitle,
    SongTitle,
    LongSongTitle,
    Section,
    /// The one line of an empty page.
    Empty,
    /// The name at the top of a small panel.
    PanelHead,
    RowTitle,
    /// The song in the player bar, and in a narrow one.
    BarTitle,
    SmallBarTitle,
    /// The name over a group of settings, and that of one.
    SettingGroup,
    /// The name over a list of places, and that of the open one in a narrow
    /// window.
    PlaceTitle,
    SettingTitle,
    Text,
    SecondLine,
    Button,
    Label,
    /// Figures of equal width.
    Time,
}

impl Type {
    pub(crate) fn style(self) -> TextStyle {
        let title = |size: f32, leading: f32, tracking: f32| {
            TextStyle::new(size, 700.)
                .family(Family::Named("Manrope"))
                .lh(leading)
                .tracking(tracking * size)
        };
        match self {
            Self::PageTitle => title(28., 34., -0.02),
            Self::SmallTitle => title(22., 27., -0.02),
            Self::LongTitle => title(19., 25., -0.01),
            Self::SongTitle => title(26., 31., -0.02),
            Self::LongSongTitle => title(17., 22., -0.01),
            Self::Section => title(18., 24., -0.01),
            Self::Empty => title(20., 26., -0.01),
            Self::PanelHead => title(15., 20., -0.01),
            Self::RowTitle => font(14., 600.).lh(20.),
            Self::BarTitle => title(15., 22., -0.01),
            Self::SmallBarTitle => title(14.5, 22., -0.01),
            Self::SettingGroup => title(16., 22., -0.01),
            Self::PlaceTitle => title(21., 27., -0.02),
            Self::SettingTitle => font(15., 600.).lh(21.),
            Self::Text => font(14., 400.).lh(20.),
            Self::SecondLine => font(13., 400.).lh(18.),
            Self::Button => font(13., 600.).lh(18.),
            Self::Label => font(12., 600.).lh(16.),
            Self::Time => font(12., 400.).lh(16.).features("'tnum' 1"),
        }
    }
}

/// The ring round what the keyboard is on. Rows and the buttons in the bar
/// have it inside, everything else 2 px clear of it.
pub(crate) fn ring(look: &Look, el: El, inside: bool) -> El {
    el.focus_ring(2., if inside { -2. } else { 2. }, look.ink)
}

/// The shadow of a cover, and of whatever floats: menus, dialogs, notices and
/// the row being dragged. High contrast draws an edge in their place.
pub(crate) fn lifted(look: &Look, el: El) -> El {
    cast(look, el, look.lift)
}

pub(crate) fn floating(look: &Look, el: El) -> El {
    cast(look, el, look.pop)
}

fn cast(look: &Look, el: El, shadows: [Shadow; 2]) -> El {
    match look.edge {
        Some(edge) => el.border(1., edge),
        None => shadows.into_iter().fold(el, El::box_shadow),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_covers_corners_follow_its_size() {
        for (side, corner) in [(40., 3.), (56., 3.), (136., 4.76), (400., 14.)] {
            assert!((radius::cover(side) - corner).abs() < 0.001, "{side}");
        }
    }
}

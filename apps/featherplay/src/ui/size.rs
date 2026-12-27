//! The four widths the design is made for. `shell` picks the class once per
//! view, from the window after zoom, and everything else asks the class
//! (`State::class`).

/// By the width of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd)]
pub(crate) enum Class {
    /// One place at a time: the song has the whole window or none of it.
    Narrow,
    Medium,
    Wide,
    ExtraWide,
}

/// The smallest window, in points before zoom.
pub(crate) const LEAST: (f32, f32) = (480., 600.);

/// The widest column of songs and their counts in History and Stats.
pub(crate) const SONG_COLUMN: f32 = 1280.;

/// From here on shelves have fixed-size covers and reserve space for Up next.
pub(crate) const FIXED_SHELVES: f32 = 1200.;

impl crate::State {
    pub(crate) fn fit_shelves(&self) -> bool {
        self.song.width() < FIXED_SHELVES
    }
}

/// Fit whole covers near their usual size. Add another before the spare
/// space would make any cover more than 24 points larger.
pub(crate) fn fit_covers(width: f32, gap: f32, side: f32) -> (f32, usize) {
    let span = width + gap;
    let stride = side + gap;
    let columns = (span / stride)
        .round()
        .max((span / (stride + 24.)).ceil())
        .max(1.);
    (span / columns - gap, columns as usize)
}

/// How long a page takes to fade out under the bar.
pub(crate) const FADE: f32 = 42.;

/// What stays at the upper edge of the page while it scrolls keeps this much from
/// it. Rows of tools that are higher than their buttons have it in themselves.
pub(crate) const STUCK: f32 = 8.;

impl Class {
    pub(crate) fn of(width: f32) -> Self {
        match width {
            w if w < 800. => Self::Narrow,
            w if w < 1040. => Self::Medium,
            w if w < 1400. => Self::Wide,
            _ => Self::ExtraWide,
        }
    }

    fn pick<T>(self, [narrow, medium, wide, extra]: [T; 4]) -> T {
        match self {
            Self::Narrow => narrow,
            Self::Medium => medium,
            Self::Wide => wide,
            Self::ExtraWide => extra,
        }
    }

    /// The song beside the library. In a narrow window it is all of it.
    pub(crate) fn song(self, window: f32) -> f32 {
        self.pick([window, 360., 400., 480.])
    }

    /// What the library must keep in view beside the song.
    pub(crate) fn library(self) -> f32 {
        self.pick([0., 368., 568., 688.])
    }

    /// The player bar is a card of this height,
    pub(crate) fn bar(self) -> f32 {
        self.pick([74., 92., 92., 92.])
    }

    /// this far from the window's edges.
    pub(crate) fn bar_gap(self) -> f32 {
        self.pick([8., 12., 12., 12.])
    }

    /// What the bar takes from the window's foot, the gap under it included.
    /// Nothing that has to be read or pressed comes to rest there.
    pub(crate) fn foot(self) -> f32 {
        self.bar() + self.bar_gap()
    }

    /// How far above the window's foot a page is gone, which is 8 above the
    /// bar's lower edge: no half line shows under the bar. It fades over `FADE`.
    pub(crate) fn page_end(self) -> f32 {
        self.bar_gap() + 8.
    }

    /// From the edge of the page to its text.
    pub(crate) fn inset(self) -> f32 {
        self.pick([20., 24., 40., 40.])
    }

    /// From the upper edge of the page to the first thing on it: as much as at its
    /// sides, as long as the window is small.
    pub(crate) fn lead(self) -> f32 {
        self.pick([20., 24., 24., 32.])
    }

    /// The same for a page that begins with its name: the line of a title has this
    /// much over its letters.
    pub(crate) fn title_lead(self) -> f32 {
        self.lead() - 6.
    }

    /// The sidebar: none (a menu instead), its icons, or its names too.
    #[cfg(test)]
    fn sidebar(self, song_open: bool) -> f32 {
        self.pick([0., 72., if song_open { 72. } else { 232. }, 232.])
    }

    /// The line at the top: the search field, or the way back.
    pub(crate) fn top(self) -> f32 {
        self.pick([52., 48., 48., 48.])
    }
}

/// The minimum for opening and resizing. Zooming an already narrow window
/// can leave as few as 320 points for the view until the next resize.
/// The height stays: a scaled laptop screen may have no more to give.
pub(crate) fn least(zoom: u8) -> (f32, f32) {
    (LEAST.0 * f32::from(zoom.max(100)) / 100., LEAST.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_classes_meet_at_the_widths_of_the_design() {
        for (width, class, song, inset) in [
            (480., Class::Narrow, 480., 20.),
            (799.5, Class::Narrow, 799.5, 20.),
            (800., Class::Medium, 360., 24.),
            (1039.5, Class::Medium, 360., 24.),
            (1040., Class::Wide, 400., 40.),
            (1399.5, Class::Wide, 400., 40.),
            (1400., Class::ExtraWide, 480., 40.),
        ] {
            let found = Class::of(width);
            assert_eq!(found, class, "{width}");
            assert_eq!((found.song(width), found.inset()), (song, inset), "{width}");
        }
        // Each class keeps its promise from its first width on.
        for width in [800., 1040., 1400.] {
            let class = Class::of(width);
            assert_eq!(
                width - class.sidebar(true) - class.song(width),
                class.library()
            );
        }
    }

    #[test]
    fn the_smallest_window_keeps_its_points_at_every_zoom() {
        for zoom in featherplay_store::Settings::ZOOMS {
            let (width, height) = least(zoom);
            assert!(width * 100. / f32::from(zoom) >= LEAST.0 - 0.01, "{zoom}");
            assert_eq!(height, 600.);
        }
        assert_eq!(least(80), LEAST);
    }
}

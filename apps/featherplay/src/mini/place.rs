//! How large the window is and where it hangs, on the screen that it is on. Its
//! edge there is chosen when it opens or is dropped, and stays while the words
//! open away from it and close again.

use rune::{Align, Display, OverlayPlacement, ScreenEdge};

use super::{GAP, fits};

/// More than this is a move, not a rounding.
const MOVED: f32 = 1.5;

/// What is free around the window: left, top, right and bottom.
pub(super) type Gaps = [f32; 4];

/// The screen that a point is on.
pub(super) fn under((x, y): (i32, i32), displays: &[Display]) -> Option<&Display> {
    let within =
        |at: i32, from: i32, long: u32| (from..from.saturating_add_unsigned(long)).contains(&at);
    displays
        .iter()
        .find(|d| within(x, d.position.0, d.size.0) && within(y, d.position.1, d.size.1))
}

/// How large a screen is without its taskbar, in points.
pub(super) fn room(display: &Display) -> (f32, f32) {
    let (_, (width, height)) = display.work_area();
    let scale = display.scale as f32;
    (width as f32 / scale, height as f32 / scale)
}

/// Which screen a window of this size is on, or else the nearest one, and what
/// is free around it there. The screens' corners are seen from the window's.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn nearest(
    screens: &[[(f32, f32); 2]],
    (width, height): (f32, f32),
) -> Option<(usize, Gaps)> {
    let off = |at: f32, from: f32, to: f32| (from - at).max(at - to).max(0.);
    let far = |[start, end]: &[(f32, f32); 2]| {
        off(width / 2., start.0, end.0) + off(height / 2., start.1, end.1)
    };
    let all = screens.iter().enumerate();
    let (i, [start, end]) = all.min_by(|(_, a), (_, b)| far(a).total_cmp(&far(b)))?;
    Some((i, [-start.0, -start.1, end.0 - width, end.1 - height]))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hang {
    /// At the top edge, so that the words open under the player.
    pub top: bool,
    align: Align,
    /// How far from that edge and from that side it was put, and how far it is,
    /// which can be less while it is larger.
    put: [f32; 2],
    is: [f32; 2],
    /// It was dropped while the words were open. The next time they open, the
    /// nearest edge is another.
    again: bool,
}

impl Hang {
    /// By the clock, wherever the taskbar is.
    pub(super) fn new(taskbar: ScreenEdge) -> Self {
        Self {
            top: taskbar == ScreenEdge::Top,
            align: if taskbar == ScreenEdge::Left {
                Align::Start
            } else {
                Align::End
            },
            put: [GAP; 2],
            is: [GAP; 2],
            again: false,
        }
    }

    /// Whether it was carried since it was last placed.
    fn moved(&self, [left, top, right, bottom]: Gaps) -> bool {
        let edge = if self.top { top } else { bottom };
        let side = if self.align == Align::Start {
            left
        } else {
            right
        };
        (edge - self.is[0]).abs() > MOVED || (side - self.is[1]).abs() > MOVED
    }

    /// Take in where it is now. `shut` while the words are, until they open.
    pub(super) fn find(&mut self, gaps: Gaps, shut: bool) {
        let moved = self.moved(gaps);
        let [left, top, right, bottom] = gaps.map(|gap| gap.max(0.));
        if moved {
            (self.align, self.put[1]) = if left < right {
                (Align::Start, left)
            } else {
                (Align::End, right)
            };
        }
        if shut && (moved || self.again) {
            self.top = top < bottom;
            self.again = false;
        } else if moved {
            // Play stays under the pointer while they close.
            self.again = true;
        } else {
            return;
        }
        self.put[0] = if self.top { top } else { bottom };
    }

    /// The zoom and the place of a window of this size on a screen with this much
    /// room. All of it is on the screen, and as near to where it was put as it can.
    pub(super) fn fit(
        &mut self,
        room: (f32, f32),
        zoom: f32,
        size: (f32, f32),
    ) -> (f32, OverlayPlacement) {
        let zoom = fits(room, zoom, size);
        let near = |put: f32, room: f32, size: f32| put.min(room - size * zoom - GAP).max(0.);
        self.is = [
            near(self.put[0], room.1, size.1),
            near(self.put[1], room.0, size.0),
        ];
        let place = OverlayPlacement::Edge {
            edge: if self.top {
                ScreenEdge::Top
            } else {
                ScreenEdge::Bottom
            },
            align: self.align,
            inset: self.is[1],
            margin: self.is[0],
        };
        (zoom, place)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: f32 = super::super::COMPACT.1;
    const LARGE: f32 = super::super::EXPANDED.1;

    /// Where a window lies, as Rune places it: its zoom, and what is free around it.
    fn lies(hang: &mut Hang, room: (f32, f32), zoom: f32, size: (f32, f32)) -> (f32, Gaps) {
        let (zoom, place) = hang.fit(room, zoom, size);
        let OverlayPlacement::Edge {
            edge,
            margin,
            align,
            inset,
        } = place
        else {
            panic!()
        };
        let rest = [
            room.0 - size.0 * zoom - inset,
            room.1 - size.1 * zoom - margin,
        ];
        let (left, right) = if align == Align::Start {
            (inset, rest[0])
        } else {
            (rest[0], inset)
        };
        let (top, bottom) = if edge == ScreenEdge::Top {
            (margin, rest[1])
        } else {
            (rest[1], margin)
        };
        (zoom, [left, top, right, bottom])
    }

    /// The top of a window of this height, and what is free around it.
    fn put(hang: &mut Hang, high: f32, room: f32) -> (f32, Gaps) {
        let (_, gaps) = lies(hang, (1300., room), 1., (super::super::WIDTH, high));
        (gaps[1], gaps)
    }

    fn whole(gaps: Gaps) -> bool {
        gaps.iter().all(|gap| *gap >= 0.)
    }

    #[test]
    fn it_is_as_large_as_its_own_screen_lets_it_be() {
        use super::super::{COMPACT, EXPANDED};
        // The rooms and zooms, and what is left of the zoom without its words
        // and with them.
        for (room, zoom, wants) in [
            ((540., 920.), 1.5, [524. / 384., 524. / 384.]),
            ((720., 920.), 1.5, [1.5, 1.5]),
            ((1920., 1032.), 1.5, [1.5, 1.5]),
            ((1920., 516.), 1.5, [1.5, 500. / EXPANDED.1]),
            ((1920., 360.), 1., [1., 344. / EXPANDED.1]),
        ] {
            let mut hang = Hang::new(ScreenEdge::Bottom);
            for (size, want) in [COMPACT, EXPANDED].into_iter().zip(wants) {
                let (is, gaps) = lies(&mut hang, room, zoom, size);
                assert_eq!((is, whole(gaps)), (want, true), "{size:?} in {room:?}");
            }
        }
        // Pinned in the middle, then made larger, and back.
        let mut hang = Hang::new(ScreenEdge::Bottom);
        hang.find([168., 300., 168., 418.], false);
        let middle = lies(&mut hang, (720., 920.), 1., COMPACT);
        let (zoom, gaps) = lies(&mut hang, (720., 920.), 1.5, COMPACT);
        assert!(zoom == 1.5 && whole(gaps), "{gaps:?}");
        hang.find(gaps, false);
        assert_eq!(lies(&mut hang, (720., 920.), 1., COMPACT), middle);
    }

    #[test]
    fn it_belongs_to_the_screen_that_most_of_it_is_on() {
        let [large, low] = [(0, 1032), (1920, 516)].map(|(x, high)| Display {
            id: None,
            name: None,
            position: (x, 0),
            size: (1920, high),
            scale: 1.,
            primary: x == 0,
        });
        let displays = [low, large];
        let on = |x| under((x, 1031), &displays).map(room);
        assert_eq!((on(1919), on(1920)), (Some((1920., 1032.)), None));
        assert_eq!(under((1920, 515), &displays).map(room), Some((1920., 516.)));
        // Seen from a window with its corner here.
        let from = |x: f32, y: f32| {
            let screens = [(1920., 516.), (0., 1032.)]
                .map(|(at, high)| [(at - x, -y), (at + 1920. - x, high - y)]);
            nearest(&screens, super::super::COMPACT).unwrap()
        };
        assert_eq!(from(1700., 40.).0, 1);
        assert_eq!(
            from(1800., 40.),
            (0, [-120., 40., 1656., 516. - 40. - SMALL])
        );
        // Under both of them it goes back up into the nearer one.
        assert_eq!(from(2500., 700.).0, 0);
        let mut hang = Hang::new(ScreenEdge::Bottom);
        hang.find(from(2500., 700.).1, false);
        assert!(whole(
            lies(&mut hang, (1920., 516.), 1., super::super::COMPACT).1
        ));
    }

    proptest::proptest! {
        #[test]
        fn wherever_it_is_dropped_all_of_it_stays_on_the_screen(
            room in (320f32..4000., 240f32..2200.),
            zoom in proptest::sample::select(vec![0.8f32, 1., 1.25, 1.5]),
            at in (-0.5f32..1.5, -0.5f32..1.5),
            opens in proptest::bool::ANY,
        ) {
            use super::super::{COMPACT, EXPANDED};
            let mut hang = Hang::new(ScreenEdge::Bottom);
            let (is, _) = lies(&mut hang, room, zoom, COMPACT);
            let free = (room.0 - COMPACT.0 * is, room.1 - COMPACT.1 * is);
            let (left, top) = (free.0 * at.0, free.1 * at.1);
            hang.find([left, top, free.0 - left, free.1 - top], opens);
            for size in [COMPACT, EXPANDED, COMPACT] {
                let (is, gaps) = lies(&mut hang, room, zoom, size);
                assert!(gaps.iter().all(|gap| *gap > -0.01), "{gaps:?}");
                let roomy = size.0 * zoom + 16. <= room.0 && size.1 * zoom + 16. <= room.1;
                assert!(is <= zoom && (is > zoom - 0.001 || !roomy), "{is} of {zoom}");
            }
        }
    }

    #[test]
    fn play_comes_back_to_its_place_when_the_words_close() {
        // Dropped so far from the top, on screens of these heights.
        for (y, room, below) in [
            (250., 760., true),
            (150., 520., true),
            (170., 520., false),
            (550., 760., false),
        ] {
            let mut hang = Hang::new(ScreenEdge::Bottom);
            hang.find([700., y, 208., room - y - SMALL], true);
            let (_, gaps) = put(&mut hang, LARGE, room);
            assert_eq!(hang.top, below, "{y} of {room}");
            hang.find(gaps, false);
            assert_eq!(put(&mut hang, SMALL, room).0, y, "{y} of {room}");
        }
        // It hangs by the clock until it is carried.
        let mut hang = Hang::new(ScreenEdge::Bottom);
        for (high, opens) in [(SMALL, true), (LARGE, false), (SMALL, true)] {
            let (top, gaps) = put(&mut hang, high, 1032.);
            assert_eq!(top, 1032. - 8. - high);
            hang.find(gaps, opens);
        }
    }

    #[test]
    fn dropped_with_its_words_it_keeps_its_side_until_they_open_again() {
        let mut hang = Hang::new(ScreenEdge::Bottom);
        put(&mut hang, LARGE, 760.);
        // Near the top now: the player is still under the words.
        hang.find([20., 10., 996., 348.], false);
        let (top, gaps) = put(&mut hang, SMALL, 760.);
        assert_eq!((hang.top, top), (false, 210.));
        hang.find(gaps, true);
        assert_eq!((hang.top, put(&mut hang, LARGE, 760.).0), (true, 210.));
    }
}

//! Where the window hangs. Its edge of the screen is chosen when it opens or
//! is dropped, and stays while the words open away from it and close again.

use rune::{Align, OverlayPlacement, ScreenEdge};

/// From the edges of the screen, until it is carried somewhere.
const GAP: f32 = 8.;
/// More than this is a move, not a rounding.
const MOVED: f32 = 1.5;

/// What is free around the window: left, top, right and bottom.
pub(super) type Gaps = [f32; 4];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hang {
    /// At the top edge, so that the words open under the player.
    pub top: bool,
    /// How far from that edge it was put, and how far it is, which can be less
    /// while it is higher.
    margin: f32,
    is: f32,
    align: Align,
    inset: f32,
    /// It was dropped while the words were open. The next time they open, the
    /// nearest edge is another.
    again: bool,
}

impl Hang {
    /// By the clock, wherever the taskbar is.
    pub(super) fn new(taskbar: ScreenEdge) -> Self {
        Self {
            top: taskbar == ScreenEdge::Top,
            margin: GAP,
            is: GAP,
            align: if taskbar == ScreenEdge::Left {
                Align::Start
            } else {
                Align::End
            },
            inset: GAP,
            again: false,
        }
    }

    /// Whether it was carried since it was last placed.
    fn moved(&self, [left, top, right, bottom]: Gaps) -> bool {
        let is = if self.top { top } else { bottom };
        let side = match self.align {
            Align::Start => left,
            Align::End => right,
            _ => self.inset,
        };
        (is - self.is).abs() > MOVED || (side - self.inset).abs() > MOVED
    }

    /// Take in where it is now. `opens` when the words are about to open.
    pub(super) fn find(&mut self, gaps: Gaps, opens: bool) {
        let moved = self.moved(gaps);
        let [left, top, right, bottom] = gaps.map(|gap| gap.max(0.));
        if moved {
            (self.align, self.inset) = if left < right {
                (Align::Start, left)
            } else {
                (Align::End, right)
            };
        }
        if opens && (moved || self.again) {
            self.top = top < bottom;
            self.again = false;
        } else if moved {
            // Play stays under the pointer while they close.
            self.again = true;
        } else {
            return;
        }
        self.margin = if self.top { top } else { bottom };
        self.is = self.margin;
    }

    /// The same place for a window of another height, inside this much room.
    pub(super) fn at(&mut self, high: f32, room: f32) -> OverlayPlacement {
        self.is = self.margin.min(room - high).max(0.);
        OverlayPlacement::Edge {
            edge: if self.top {
                ScreenEdge::Top
            } else {
                ScreenEdge::Bottom
            },
            align: self.align,
            inset: self.inset,
            margin: self.is,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: f32 = 202.;
    const LARGE: f32 = 402.;

    /// The top of a window that hangs there, and what is free around it.
    fn put(hang: &mut Hang, high: f32, room: f32) -> (f32, Gaps) {
        let OverlayPlacement::Edge { edge, margin, .. } = hang.at(high, room) else {
            panic!()
        };
        let top = if edge == ScreenEdge::Top {
            margin
        } else {
            room - margin - high
        };
        assert!(top >= 0. && top + high <= room, "{top} of {room}");
        (top, [900., top, hang.inset, room - top - high])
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

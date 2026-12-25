//! Where the mini player was put, stored as the `[mini_place]` table of the settings.

use serde::{Deserialize, Serialize};

/// How far from the two nearest edges of its screen's work area the mini player was
/// put, in points, so that it is as near as it can be on a screen whose resolution,
/// scale or taskbar has changed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MiniPlace {
    /// From the top edge, or else from the bottom one.
    pub top: bool,
    /// From the left edge, or else from the right one.
    pub left: bool,
    /// How far from the one and from the other.
    pub gaps: [f32; 2],
    /// How high it was then without its words, in its own points. The first ones were
    /// kept without it.
    #[serde(default = "first")]
    pub high: f32,
    /// The screen: what the system calls it, and where it lay on the desktop (left, top,
    /// width, height, in physical pixels). A place on a screen that is gone waits for it.
    pub screen: String,
    pub bounds: [i64; 4],
}

fn first() -> f32 {
    202.
}

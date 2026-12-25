//! Where the mini player opens (`mini_corner`), and where it was put, stored as the
//! `[mini_place]` table of the settings.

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

/// Where the mini player opens until it is put elsewhere. Only Linux asks, whose desktops
/// have their trays in different places.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MiniCorner {
    /// By the tray icon, or else on the side that has a panel.
    #[default]
    Tray,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl MiniCorner {
    /// In Settings' order.
    pub const ALL: [MiniCorner; 5] = [
        MiniCorner::Tray,
        MiniCorner::TopLeft,
        MiniCorner::TopRight,
        MiniCorner::BottomLeft,
        MiniCorner::BottomRight,
    ];
}

//! An in-window menu (`MenuPanel`) opens over `t-unfold`, 160 ms on `ease-out`, its rows
//! staying put under the edge that moves but for a 6 px slide from the anchor's side, down
//! and up (2026-12-17): a quarter of the way in, the song menu's rows sit within 6 px of where
//! they stay (riding the edge, they were a hundred and more away), and the menu is whole by
//! 168 ms (the old 220 ms drawer was still creeping there). Home, offscreen on a frozen clock
//! at 240 Hz; no window is shown, no request goes out.

use featherplay::ui::{SongMenu, TrackRow};
use image::RgbaImage;
use slint::ComponentHandle;

use crate::support::{dist, frames, home_at, label, shown};

/// The pixels inside `r` where `a` and `b` differ.
fn differ(a: &RgbaImage, b: &RgbaImage, r: label::LogicalRect) -> usize {
    let (x0, y0) = (r.origin.x.max(0.0) as u32, r.origin.y.max(0.0) as u32);
    let x1 = ((r.origin.x + r.size.width) as u32).min(a.width());
    let y1 = ((r.origin.y + r.size.height) as u32).min(a.height());
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| dist(a.get_pixel(x, y).0, b.get_pixel(x, y).0) > 6)
        .count()
}

/// Opens the song menu at (400, `y`) and returns how far its "Play next" row is from where it
/// stays, 40 ms in, and the pixels where the frame at 168 ms differs from the settled one.
fn unfold(scene: &featherplay::snapshot::Scene, y: f32) -> (f32, usize) {
    let (ui, w) = (&scene.ui, scene.ui.window());
    let menu = ui.global::<SongMenu>();
    let row = TrackRow {
        id: "menu-unfold".into(),
        title: "A song".into(),
        artist: "An artist".into(),
        ..Default::default()
    };
    frames(w, 10, |i| {
        if i == 0 {
            menu.invoke_show(row.clone(), 400.0, y, y);
        }
    });
    // Riding the edge, it was still outside the card here.
    let early =
        label::rect(&label::find(scene, "Play next").expect("Play next isn't shown 40 ms in"))
            .origin
            .y;
    frames(w, 32, |_| {});
    let at_168 = shown(scene);
    frames(w, 60, |_| {});
    let settled = shown(scene);
    let rest = label::rect(&label::find(scene, "Play next").expect("no Play next"))
        .origin
        .y;
    let panel = label::rect(&label::find(scene, "Song menu").expect("no Song menu"));
    menu.invoke_close();
    frames(w, 60, |_| {});
    (early - rest, differ(&at_168, &settled, panel))
}

#[test]
fn a_menu_unfolds_quickly_its_rows_still() {
    let scene = home_at(1280, 800, 1.0);
    frames(scene.ui.window(), 30, |_| {});
    // Room below: it opens down, its rows a little nearer the anchor above.
    let (off, left) = unfold(&scene, 120.0);
    assert!(
        (-6.0..-0.5).contains(&off),
        "opening down, 40 ms in the rows are {off} px off"
    );
    assert_eq!(
        left, 0,
        "opening down, the menu still moves at 168 ms ({left} px)"
    );
    // None: it opens up, its rows a little nearer the anchor below.
    let (off, left) = unfold(&scene, 760.0);
    assert!(
        (0.5..6.0).contains(&off),
        "opening up, 40 ms in the rows are {off} px off"
    );
    assert_eq!(
        left, 0,
        "opening up, the menu still moves at 168 ms ({left} px)"
    );
}

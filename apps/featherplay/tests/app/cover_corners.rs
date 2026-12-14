//! A cover's art is clipped round its corners in both rendering paths, on the offscreen platform:
//! the cached BGRA layer (`CoverArtCached`, used by rounded non-crossfading covers such as song
//! rows and cards) and the uncached path (`CoverArtBody`, used by crossfading covers and covers
//! whose radius animates). Slint rounds a `clip` only by a radius bound in that component: set
//! from outside, the art's corners came out square, poking out from under the rounded veil of
//! the playing song's row (reported 2026-12-12).

use std::ops::ControlFlow;

use crate::support::{frames, label, scene_at};
use featherplay::offscreen;
use featherplay::ui::{LibraryData, Player, Theme};
use i_slint_core::items::{ClippedImage, ImageItem};
use slint::{ComponentHandle, Image, Model, Rgb8Pixel, Rgba8Pixel, SharedPixelBuffer};

fn near(a: Rgba8Pixel, b: Rgba8Pixel) -> bool {
    a.r.abs_diff(b.r) <= 12 && a.g.abs_diff(b.g) <= 12 && a.b.abs_diff(b.b) <= 12
}

fn check_corners(
    shot: &SharedPixelBuffer<Rgba8Pixel>,
    rect: i_slint_core::lengths::LogicalRect,
    scale: f32,
    sample_bg: impl FnOnce(f32, f32, f32, f32) -> (f32, f32),
    what: &str,
) {
    let width = shot.width() as usize;
    let at = |x: f32, y: f32| shot.as_slice()[y as usize * width + x as usize];
    let (left, top) = ((rect.min_x() * scale).ceil(), (rect.min_y() * scale).ceil());
    let (right, bottom) = (
        (rect.max_x() * scale).floor() - 1.0,
        (rect.max_y() * scale).floor() - 1.0,
    );
    let (bx, by) = sample_bg(left, top, right, bottom);
    let bg = at(bx, by);
    let art = at((left + right) / 2.0, (top + bottom) / 2.0);
    assert!(
        !near(art, bg),
        "{what}: the art {art:?} can't be told from the ground {bg:?}"
    );
    for (x, y) in [(left, top), (right, top), (left, bottom), (right, bottom)] {
        let corner = at(x, y);
        assert!(
            near(corner, bg),
            "{what}: the art fills its corner at ({x}, {y}): {corner:?} where the ground is {bg:?}"
        );
    }
}

#[test]
fn a_song_rows_art_leaves_its_rounded_corners_to_the_row() {
    // Liked songs at 150 %: the rows' covers (40 px, rounded 4 px) draw through `CoverArtCached`
    // so their rounded clip and hairline edge are rasterised once into a cached BGRA layer.
    let scale = 1.5;
    let scene = scene_at(1600, 1100, scale, "library", false);
    let w = scene.ui.window();
    let liked = scene.ui.global::<LibraryData>().get_liked();
    let track = liked
        .iter()
        .find(|t| t.cover.size().width > 0)
        .expect("a liked song with art");
    // The cover's play button spans the cover.
    let play = format!("Play {}", track.title);
    let rect = label::shown_where(w, |_, l| l == play)
        .iter()
        .map(label::rect)
        .next()
        .expect("the song's cover on screen");

    let shot = offscreen::shown(w).expect("shown");
    check_corners(
        &shot,
        rect,
        scale,
        |left, top, _, bottom| (left - 4.0, (top + bottom) / 2.0),
        "song row",
    );
}

#[test]
fn an_uncached_crossfade_cover_keeps_its_rounded_corners() {
    // The player bar's cover (`crossfade: true`, 56 px, rounded `Theme.r-m` = 10 px) stays on
    // the uncached `CoverArtBody` path when its art matches its physical size (84 px at 150 %).
    // Checked in light mode at rest and mid-crossfade (`under` + new art).
    let scale = 1.5;
    let scene = scene_at(1600, 1100, scale, "library", false);
    scene.theme(false);
    let w = scene.ui.window();
    let px = (scene.ui.global::<Theme>().get_bar_cover() * scale).round() as u32;
    let solid = |r: u8, g: u8, b: u8| {
        let mut buf = SharedPixelBuffer::<Rgb8Pixel>::new(px, px);
        for p in buf.make_mut_slice() {
            *p = Rgb8Pixel::new(r, g, b);
        }
        Image::from_rgb8(buf)
    };
    scene.ui.global::<Player>().set_cover(solid(20, 90, 210));
    frames(w, 60, |_| {});

    let bar_button = label::shown_where(w, |_, l| l.starts_with("Now playing: "))
        .into_iter()
        .next()
        .expect("the player bar's cover button");
    let mut art_rect = None;
    bar_button.visit_descendants(|item| {
        let has_art = item
            .downcast::<ImageItem>()
            .is_some_and(|i| i.as_pin_ref().source().size().width == px)
            || item
                .downcast::<ClippedImage>()
                .is_some_and(|i| i.as_pin_ref().source().size().width == px);
        if has_art {
            art_rect = Some(label::rect(item));
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(())
    });
    let rect = art_rect.expect("the bar cover's image");

    let shot = offscreen::shown(w).expect("shown");
    check_corners(
        &shot,
        rect,
        scale,
        |left, top, _, bottom| (left - 6.0, (top + bottom) / 2.0),
        "bar cover settled",
    );

    // Mid-crossfade: a contrasting cover dissolves over `under` inside the same rounded clip.
    scene.ui.global::<Player>().set_cover(solid(210, 40, 60));
    frames(w, 8, |_| {});
    let mid = offscreen::shown(w).expect("shown mid-crossfade");
    check_corners(
        &mid,
        rect,
        scale,
        |left, top, _, bottom| (left - 6.0, (top + bottom) / 2.0),
        "bar cover crossfading",
    );
}

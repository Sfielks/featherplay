//! The lyrics fade where they used to pop. A song change: as the next song's lookup starts,
//! the lines of the song left fade out over `t-fast` (they were dropped in one frame); the
//! next song's lines fade in over `t-page` as they come (they appeared in one frame, over the
//! skeleton dropped in the same one). A translation or romanization fades in as it lands under
//! its line. Now playing's full view, motion on, the clock frozen; the test plays the lookup's
//! part. No window is shown.

use crate::support::{far, idle, label, scene_at, shown, step};
use featherplay::ui::{LyricDecoration, LyricsData, LyricsState};
use slint::{ComponentHandle, Model, ModelRc, VecModel};

/// The pixels that are another colour altogether in `b` than in `a`: text come or gone.
fn changed(a: &image::RgbaImage, b: &image::RgbaImage) -> usize {
    a.pixels()
        .zip(b.pixels())
        .filter(|(p, q)| far(p.0, q.0))
        .count()
}

#[test]
fn a_song_change_fades_the_lines_out_and_in() {
    let scene = scene_at(1280, 800, 1.0, "now-playing", false);
    let data = scene.ui.global::<LyricsData>();
    data.invoke_toggle_view();
    idle(&scene, 150);
    assert_eq!(data.get_state(), LyricsState::Synced);
    assert!(data.get_showing(), "the full view didn't open");
    let rest = shown(&scene);

    // The lookup starts: the lines are still there in its first frame, gone a moment later.
    data.set_state(LyricsState::Loading);
    step(&scene);
    let first = changed(&rest, &shown(&scene));
    idle(&scene, 60);
    let gone = changed(&rest, &shown(&scene));
    assert!(gone > 2000, "the lines didn't go ({gone} px changed)");
    assert!(
        first * 10 < gone,
        "the lines left dropped at once: {first} px changed in the first frame, {gone} once gone"
    );

    // The lines come: barely there in their first frame, then as they were.
    idle(&scene, 100);
    data.set_track_gen(data.get_track_gen() + 1);
    data.set_state(LyricsState::Synced);
    step(&scene);
    let coming = changed(&rest, &shown(&scene));
    idle(&scene, 150);
    let back = changed(&rest, &shown(&scene));
    assert!(
        coming > gone / 2,
        "the lines popped in: {coming} px off in their first frame, {gone} with none"
    );
    assert!(back * 10 < gone, "the lines didn't settle ({back} px off)");
}

/// The pixels inside `r` that are another colour altogether in `b` than in `a`.
fn changed_in(a: &image::RgbaImage, b: &image::RgbaImage, r: label::LogicalRect) -> usize {
    let (x0, y0) = (r.min_x().max(0.0) as u32, r.min_y().max(0.0) as u32);
    let x1 = (r.max_x() as u32).min(a.width());
    let y1 = (r.max_y() as u32).min(a.height());
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| far(a.get_pixel(x, y).0, b.get_pixel(x, y).0))
        .count()
}

/// A translation landing under a line fades in, where it appeared in one frame.
#[test]
fn a_translation_fades_in_as_it_lands() {
    let scene = scene_at(1280, 800, 1.0, "now-playing", false);
    let data = scene.ui.global::<LyricsData>();
    data.invoke_toggle_view();
    idle(&scene, 150);
    assert!(data.get_showing(), "the full view didn't open");
    let n = data.get_lines().row_count();
    let current = usize::try_from(data.get_current()).expect("a line playing");
    let rows: Vec<LyricDecoration> = (0..n)
        .map(|i| LyricDecoration {
            romanization: "".into(),
            translation: format!("Translated line {i}").into(),
        })
        .collect();
    data.set_translation_on(true);
    data.set_has_translation(true);
    data.set_decorations(ModelRc::new(VecModel::from(rows)));
    step(&scene);
    let first = shown(&scene);
    let name = format!("Translated line {current}");
    let r = label::rects(&scene, &name)[0];
    idle(&scene, 100);
    let rest = shown(&scene);
    let ink = changed_in(&first, &rest, r);
    assert!(
        ink > 50,
        "the translation showed in full in its first frame ({ink} px from its rest)"
    );
    idle(&scene, 10);
    assert_eq!(changed_in(&rest, &shown(&scene), r), 0, "it didn't settle");
}

/// Mean brightness delta above the ground pixel `(4, 4)` inside logical rect `r` (at 100 % scale).
fn ink_brightness(img: &image::RgbaImage, r: label::LogicalRect) -> f64 {
    let bg = img.get_pixel(4, 4).0;
    let (x0, y0) = (r.min_x().max(0.0) as u32, r.min_y().max(0.0) as u32);
    let x1 = (r.max_x().max(0.0) as u32).min(img.width());
    let y1 = (r.max_y().max(0.0) as u32).min(img.height());
    let mut sum = 0u64;
    let mut n = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            let p = img.get_pixel(x, y).0;
            sum += (0..3).map(|c| u64::from(p[c].abs_diff(bg[c]))).sum::<u64>();
            n += 1;
        }
    }
    sum as f64 / n.max(1) as f64
}

/// Captures the mini player's presented frame as RGBA.
fn mini_shown(mini: &featherplay::ui::MiniPlayer) -> image::RgbaImage {
    let px = featherplay::offscreen::shown(mini.window()).expect("mini shown");
    image::RgbaImage::from_raw(px.width(), px.height(), px.as_bytes().to_vec()).expect("image")
}

/// Advances the frozen clock by `n` 240 Hz frames and presents the mini player.
fn mini_steps(scene: &featherplay::snapshot::Scene, mini: &featherplay::ui::MiniPlayer, n: usize) {
    for _ in 0..n {
        featherplay::offscreen::advance(crate::support::FRAME_240);
        scene.run_queued();
        featherplay::offscreen::present(mini.window()).expect("present");
    }
}

/// In the mini player, blurred lines fade their ink through the blur group's opacity rather than
/// re-blurring on every frame, word-timed blurred lines match whole-line brightness without
/// double-dimming, and lines near the stage's 18 px edges still fade with effects on or off.
#[test]
fn mini_blurred_ink_and_edge_fades_keep_their_look() {
    use featherplay::ui::{Frame, LyricPart, LyricWord, LyricWordLine, MiniData, Theme};

    crate::support::long_lyrics();
    let scene = featherplay::snapshot::Scene::new(1280, 800, false, true).expect("scene");
    scene.sound(true).expect("player");
    scene.open("now-playing").expect("now playing");
    scene.theme(true);
    scene.ui.show().expect("show");
    scene.settle();
    let data = scene.ui.global::<LyricsData>();
    data.invoke_toggle_view();
    scene.settle();
    data.invoke_toggle_view();
    scene.settle();
    assert_eq!(data.get_state(), LyricsState::Synced);

    scene.ui.hide().expect("hide");
    scene.ui.global::<Frame>().set_hidden(true);
    featherplay::memory::hidden(&scene.ctx, true);
    let mini = featherplay::mini::create_for_snapshot(&scene.ctx, true).expect("mini player");
    mini.global::<Theme>().set_backdrop(2);
    mini.global::<Theme>().set_motion(false);
    mini.global::<MiniData>().set_pinned(true);
    mini.show().expect("show");
    mini.global::<MiniData>().set_active(false);
    scene.settle();
    featherplay::offscreen::freeze_clock();

    let (lw, lh) = featherplay::mini::SIZE_LYRICS;
    crate::support::resize(mini.window(), lw as u32, lh as u32);
    data.set_effects(true);
    featherplay::mini::backdrop_changed();
    data.set_current(13);
    featherplay::mini::lyrics_changed(&scene.ctx);
    mini_steps(&scene, &mini, 160);

    // 1. As line 13 exits, it becomes blurred and fades monotonically through the blur group's
    // opacity (still easing after `dof-blur` settles at 220 ms) while keeping its blur cached.
    let lines = data.get_lines();
    let line13 = lines.row_data(13).expect("line 13").to_string();
    let next_idx = (15..lines.row_count())
        .find(|&i| !lines.row_data(i).unwrap_or_default().is_empty())
        .expect("next non-empty line");
    let line_next = lines.row_data(next_idx).expect("next line").to_string();
    data.set_current(14);
    featherplay::mini::lyrics_changed(&scene.ctx);
    mini_steps(&scene, &mini, 15); // 60 ms: blurred, ink-k early in ease
    let r13 = label::rects(mini.window(), &line13)[0];
    let early = ink_brightness(&mini_shown(&mini), r13);
    mini_steps(&scene, &mini, 40); // 220 ms: dof-blur settled, ink-k tail
    let mid = ink_brightness(&mini_shown(&mini), r13);
    let blurs = featherplay::offscreen::group_blur_images(mini.window()).expect("blurs");
    assert!(
        blurs.iter().any(|b| !b.glow && b.sigma > 0.0),
        "no depth-of-field group blur cached in mini player"
    );
    mini_steps(&scene, &mini, 80); // +320 ms: settled at c-past (0.38)
    let rest_img = mini_shown(&mini);
    let past_whole = ink_brightness(&rest_img, r13);
    let r_next = label::rects(mini.window(), &line_next)[0];
    let next_whole = ink_brightness(&rest_img, r_next);
    assert!(
        early > mid * 1.1 && mid > past_whole,
        "blurred exiting line did not fade smoothly through rest (60 ms {early:.2}, 220 ms {mid:.2}, rest {past_whole:.2})"
    );
    assert!(
        past_whole > 1.5 && next_whole > past_whole,
        "settled mini blurred levels look wrong (past {past_whole:.2}, next {next_whole:.2})"
    );

    // 2. Word-timed blurred lines apply the ink level once (via the blur group), matching whole
    // lines at the same distance instead of double-dimming.
    let word_lines: Vec<LyricWordLine> = (0..lines.row_count())
        .map(|i| {
            let text = lines.row_data(i).unwrap_or_default();
            let words = if text.is_empty() {
                Vec::new()
            } else {
                vec![LyricWord {
                    parts: ModelRc::new(VecModel::from(vec![LyricPart {
                        text,
                        start: (i as i32) * 2000,
                        end: (i as i32) * 2000 + 1500,
                    }])),
                    space: false,
                }]
            };
            LyricWordLine {
                words: ModelRc::new(VecModel::from(words)),
            }
        })
        .collect();
    data.set_word_lines(ModelRc::new(VecModel::from(word_lines)));
    data.set_progress(14 * 2000 + 750);
    featherplay::mini::lyrics_changed(&scene.ctx);
    mini_steps(&scene, &mini, 160);
    let word_img = mini_shown(&mini);
    let past_word = ink_brightness(&word_img, label::rects(mini.window(), &line13)[0]);
    let next_word = ink_brightness(&word_img, label::rects(mini.window(), &line_next)[0]);
    assert!(
        (past_word - past_whole).abs() < past_whole * 0.25
            && (next_word - next_whole).abs() < next_whole * 0.25,
        "word-timed blurred lines dimmed differently from whole lines (past {past_word:.2} vs {past_whole:.2}, next {next_word:.2} vs {next_whole:.2})"
    );
    data.set_word_lines(ModelRc::new(VecModel::default()));
    featherplay::mini::lyrics_changed(&scene.ctx);
    mini_steps(&scene, &mini, 40);

    // 3. Edge fade: find a settled current line that places a non-empty neighbour inside the
    // stage's 18 px edge band (40..242 px in the expanded 368x332 mini player), then check it
    // fades relative to an interior line both with effects on and with effects off.
    let (cur_for_edge, edge_idx, edge_rect, edge_dist, interior_idx) = (14..30)
        .find_map(|cur| {
            data.set_current(cur);
            featherplay::mini::lyrics_changed(&scene.ctx);
            mini_steps(&scene, &mini, 10);
            let edge =
                ((cur - 5).max(0)..(cur + 6).min(lines.row_count() as i32)).find_map(|i| {
                    let t = lines.row_data(i as usize)?.to_string();
                    if t.is_empty() {
                        return None;
                    }
                    let r = label::rects(mini.window(), &t).into_iter().next()?;
                    let cy = (r.min_y() + r.max_y()) * 0.5;
                    let dist = (cy - 40.0).min(242.0 - cy);
                    (dist > 1.0 && dist < 14.0).then_some((i as usize, r, dist))
                })?;
            let interior = ((cur + 1)..(cur + 5).min(lines.row_count() as i32)).find(|&i| {
                let Some(t) = lines.row_data(i as usize) else {
                    return false;
                };
                !t.is_empty()
                    && label::rects(mini.window(), &t).into_iter().any(|r| {
                        let cy = (r.min_y() + r.max_y()) * 0.5;
                        cy > 60.0 && cy < 222.0
                    })
            })? as usize;
            Some((cur, edge.0, edge.1, edge.2, interior))
        })
        .expect("expected a line inside the stage's 18 px edge fade band");
    data.set_current(cur_for_edge);
    featherplay::mini::lyrics_changed(&scene.ctx);
    let interior_text = lines.row_data(interior_idx).expect("interior").to_string();
    for on in [true, false] {
        data.set_effects(on);
        featherplay::mini::backdrop_changed();
        mini_steps(&scene, &mini, 120);
        let img = mini_shown(&mini);
        let interior = ink_brightness(&img, label::rects(mini.window(), &interior_text)[0]);
        let edge = ink_brightness(&img, edge_rect);
        assert!(
            edge < interior * 0.85,
            "effects={on}: edge line {edge_idx} ({edge_dist:.1} px from stage edge) did not fade ({edge:.2} vs interior {interior:.2})"
        );
    }
}

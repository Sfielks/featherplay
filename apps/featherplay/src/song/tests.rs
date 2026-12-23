use super::*;
use crate::ui::light::{Cells, SIDE};
use crate::ui::look::Look as Colours;

/// The inks on a white, a black, a grey and a very colourful cover.
#[test]
fn every_ink_can_be_read_on_every_cover() {
    let bright: Cells = std::array::from_fn(|i| {
        let (x, y) = ((i % SIDE) as f32, (i / SIDE) as f32);
        let turn = (x + y) / SIDE as f32 * std::f32::consts::TAU;
        [
            0.45 + 0.4 * (y / SIDE as f32),
            0.26 * turn.cos(),
            0.26 * turn.sin(),
        ]
    });
    let covers = [
        ("white", Some([[1., 0., 0.]; SIDE * SIDE])),
        ("black", Some([[0., 0., 0.]; SIDE * SIDE])),
        ("grey", Some([[0.6, 0., 0.]; SIDE * SIDE])),
        ("bright", Some(bright)),
        ("none", None),
    ];
    for dark in [true, false] {
        let t = Theme::new(&Default::default(), dark);
        let look = Colours::new(&t);
        for (name, cover) in &covers {
            let ground = Ground::new(cover.as_ref(), &t, &look);
            let inks = inks(&ground, &t, &look);
            for (what, ink, least) in [
                ("sung", inks.voice, 10.),
                ("to come", inks.ahead, 6.),
                ("next", inks.near, 4.5),
                ("read", inks.read, 4.5),
                ("quiet", inks.quiet, 4.5),
                ("near", inks.soft, 3.),
                ("far", inks.softer, 2.3),
            ] {
                let found = ground.least(ink);
                assert!(found >= least, "{what} on {name}, dark {dark}: {found:.2}");
            }
        }
    }
}

#[cfg(feature = "probe")]
#[test]
fn the_next_songs_colours_take_their_time_over_the_last_ones() {
    use featherplay_controller::controller::UiEvent;
    use rune::{Env, Runtime, tooling::HeadlessScopeGuard};
    use std::time::Duration;

    fn rest(rt: &mut Runtime<State>) {
        while !art::perf_ready(&rt.state) {
            std::thread::park_timeout(Duration::from_millis(2));
            rt.frame(0.);
        }
        // The first frame of a movement counts as a short one, however long it is.
        rt.frame(0.1);
        rt.frame(2.);
    }
    let _scope = HeadlessScopeGuard::enter();
    let s = crate::probe::start("still-lyrics", true).unwrap();
    // The accent follows the cover, so the theme changes with the song too.
    assert_eq!(s.settings.accent, featherplay_store::Accent::Cover);
    let mut rt = crate::shell::app(s).headless_runtime((1100., 760.), Env::new(true, 1.));
    rt.frame(0.);
    rest(&mut rt);
    let tone = |rt: &Runtime<State>| *rt.state.song.bar().unwrap();
    // How much of the next one's the bar has at its left end and at its right.
    let ends = |from: &controls::Tones, at: &controls::Tones, to: &controls::Tones| {
        let far = |a: [f32; 3], b: [f32; 3]| {
            let d: [f32; 3] = std::array::from_fn(|i| a[i] - b[i]);
            d.iter().map(|v| v * v).sum::<f32>().sqrt()
        };
        [0, at.len() - 1].map(|i| 1. - far(at[i], to[i]) / far(from[i], to[i]))
    };
    let last = tone(&rt);
    let mut p = rt.state.player.clone().unwrap();
    p.current = p.upcoming.first().cloned();
    rt.update(|s, _| s.event(UiEvent::Player(p)));
    rt.frame(0.);
    for _ in 0..6 {
        rt.frame(1. / 60.);
    }
    let between = tone(&rt);
    rest(&mut rt);
    let next = tone(&rt);
    let [left, right] = ends(&last, &between, &next);
    assert!(left > right + 0.1 && right < 0.9, "{left} {right}");
    // Shuffle's wave goes over the bar alone, and all on it can be read meanwhile.
    let ground = |rt: &Runtime<State>| rt.state.song.light.pixels().unwrap().signature();
    let (page, rests) = (ground(&rt), controls::on_page(&rt.state));
    let shuffle = |rt: &mut Runtime<State>, on| {
        let mut p = rt.state.player.clone().unwrap();
        p.shuffle = on;
        rt.update(|s, _| s.event(UiEvent::Player(p)));
        rt.frame(0.);
    };
    shuffle(&mut rt, true);
    let mut waves = 0;
    for _ in 0..90 {
        rt.frame(1. / 60.);
        let bar = controls::on_page(&rt.state);
        waves += usize::from(bar != rests);
        let on = &rt.state.look.light;
        for ink in [on.ink, on.ink2] {
            let ink = ink.luminance() + 0.05;
            assert!(bar.iter().all(|c| ink / (c.luminance() + 0.05) >= 4.5));
        }
    }
    assert!((20..80).contains(&waves), "{waves} frames");
    assert_eq!((ground(&rt), controls::on_page(&rt.state)), (page, rests));
    // It gives way to another song, whose colours are still on their way then.
    shuffle(&mut rt, false);
    shuffle(&mut rt, true);
    let run = |rt: &mut Runtime<State>| {
        for _ in 0..10 {
            rt.frame(1. / 60.);
        }
    };
    // The tones without a wave, but for the rounding to bytes.
    let calm = |rt: &Runtime<State>| {
        let tones = tone(rt);
        let shown = controls::on_page(&rt.state);
        shown.iter().enumerate().all(|(i, c)| {
            let (c, want) = (c.to_oklab(), tones[i % tones.len()]);
            (0..3).all(|k| (c[k] - want[k]).abs() < 0.01)
        })
    };
    run(&mut rt);
    assert!(!calm(&rt));
    let mut p = rt.state.player.clone().unwrap();
    p.current = p.upcoming.get(1).cloned();
    rt.update(|s, _| s.event(UiEvent::Player(p)));
    rt.frame(0.);
    run(&mut rt);
    assert!(calm(&rt) && rt.state.song.turn.is_some());
    rest(&mut rt);
    let next = tone(&rt);
    // Faded into each other, the next one's come with its sound, before its name.
    let mut p = rt.state.player.clone().unwrap();
    p.current = p.upcoming.last().cloned();
    p.crossfade = Some(Duration::from_secs(4));
    let name = |rt: &Runtime<State>| rt.state.current().unwrap().id.clone();
    let playing = name(&rt);
    rt.update(|s, _| s.event(UiEvent::Player(p)));
    rt.frame(0.);
    while !art::perf_ready(&rt.state) {
        std::thread::park_timeout(Duration::from_millis(2));
        rt.frame(0.);
    }
    rt.frame(1.2);
    assert_eq!(name(&rt), playing);
    assert!(rt.state.song.turn.is_some());
    let to = controls::even(rt.state.song.bar.unwrap());
    let [left, right] = ends(&next, &tone(&rt), &to);
    assert!(left > right + 0.02 && right < 0.9, "{left} {right}");
}

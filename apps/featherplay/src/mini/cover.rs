use std::sync::Arc;

use rune::{Curve, El, Pixels, Transition, el};

use super::Frame;
use crate::ui::motion;

// Keep the last displayed sleeve through a cache miss. Only a live request
// can replace it, so a failed load or missing URL clears it immediately.
pub(super) fn waiting(
    frame: &Frame,
    old: &Frame,
    pixels: Option<&Pixels>,
    pending: bool,
) -> Option<Pixels> {
    pixels
        .filter(|_| pending && Arc::ptr_eq(&frame.source, &old.source))
        .cloned()
}

pub(super) fn tile(pixels: &Pixels, size: f32, moving: bool) -> El {
    let fade = motion::fade(Curve::tween(
        if moving { 0.24 } else { 0.12 },
        motion::EASE_OUT,
    ));
    let (id, version) = pixels.signature();
    el().size(size, size)
        .key(format!("mini-cover-{id}-{version}"))
        .pixels(pixels)
        .transition(Transition::opacity())
        .transition_motion(fade, fade)
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn a_song_change_holds_the_cover_until_the_new_pixels_can_fade_in() {
    use featherplay_controller::controller::UiEvent;
    use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("still-mini-player", true).unwrap();
    let before = Frame::new(&s, None);
    let mut player = s.player.clone().unwrap();
    player.current = Some(player.upcoming[0].clone());
    s.event(UiEvent::Player(player));
    let after = Frame::new(&s, Some(&before));
    assert_ne!(before.id(), after.id());
    let red = Pixels::from_rgba(1, 1, vec![255, 0, 0, 255]);
    let blue = Pixels::from_rgba(1, 1, vec![0, 0, 255, 255]);
    let held = waiting(&after, &before, Some(&red), true).unwrap();
    assert_eq!(held.signature(), red.signature());
    assert!(waiting(&after, &before, Some(&red), false).is_none());
    s.event(UiEvent::Account { signed_in: true });
    let other = Frame::new(&s, None);
    assert!(waiting(&other, &after, Some(&held), true).is_none());

    let key = |pixels: &Pixels| {
        let (id, version) = pixels.signature();
        format!("mini-cover-{id}-{version}")
    };
    let mut rt = Runtime::new(
        held,
        |pixels, _| el().child(tile(pixels, 64., true)),
        (64., 64.),
        Env::new(true, 1.),
    );
    rt.frame(0.);
    assert_eq!(rt.presented(&key(&red)).unwrap().1, 1.);
    assert!(rt.presented(&key(&blue)).is_none());
    rt.update(|pixels, tx| {
        *pixels = blue.clone();
        tx.animated();
    });
    rt.frame(0.);
    rt.frame(0.04);
    for (layer, pixels) in [("outgoing", &red), ("incoming", &blue)] {
        let (bounds, opacity) = rt.presented(&key(pixels)).expect(layer);
        assert_eq!(bounds, [0., 0., 64., 64.]);
        assert!(0. < opacity && opacity < 1., "{layer} opacity {opacity}");
    }
    for _ in 0..18 {
        rt.frame(1. / 60.);
    }
    assert!(rt.presented(&key(&red)).is_none());
    assert_eq!(rt.presented(&key(&blue)).unwrap().1, 1.);
    assert!(!rt.frame(1. / 60.));
}

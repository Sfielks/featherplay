//! Keep the current cover mounted through a track change. Only the outgoing
//! sleeve fades, so a cache miss still starts the incoming request immediately.

use std::time::Duration;

use featherplay_core::model::Track;
use rune::{El, Live, Tx, WakeKey};

use crate::{State, art, ui::motion::Motion};

const WAKE: WakeKey = WakeKey::new(u64::from_be_bytes(*b"bar-art "));

#[derive(Default)]
pub(super) enum Dissolve {
    #[default]
    Idle,
    Clear,
    Start(String),
    Waiting(String, f64),
    Fading(String, Fade),
}

/// How much of the last sleeve still covers the new one. The opacity is live,
/// so the fade asks for no view commits until the layer goes.
pub(super) struct Fade {
    cover: Motion,
    opacity: Live<f32>,
}

impl Fade {
    fn start(tx: &Tx) -> Self {
        let mut cover = Motion::default();
        cover.jump(true);
        cover.step(false, tx.into());
        Self {
            cover,
            opacity: Live::new(1.),
        }
    }
}

pub(super) fn change(s: &mut State, next: Option<&Track>) {
    let Some(next) = next.and_then(art::track_url) else {
        s.controls.cover = Dissolve::Clear;
        return;
    };
    // Several player events can arrive together. Keep the last sleeve the
    // user saw, skipping tracks which never made it to the screen.
    if matches!(s.controls.cover, Dissolve::Start(_) | Dissolve::Waiting(..)) {
        return;
    }
    if let Some(old) = s.current().and_then(art::track_url)
        && old != next
        && art::dominant_for(s, &old).is_some()
    {
        s.controls.cover = Dissolve::Start(old.into_owned());
    }
}

/// Only the playing surface can borrow the previous sleeve. List rows
/// and integrations must always resolve their own song.
pub(crate) fn pending(s: &State) -> Option<&str> {
    match &s.controls.cover {
        Dissolve::Start(url) | Dissolve::Waiting(url, _) => Some(url),
        _ => None,
    }
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    use Dissolve::*;
    let now = tx.clock();
    let (old, until) = match &s.controls.cover {
        Idle => return false,
        Clear => return clear(s, tx),
        Start(url) => (url, now + 2.),
        Waiting(url, until) => (url, *until),
        Fading(url, _) => (url, f64::INFINITY),
    };
    let Some(next) = s.current().and_then(art::track_url) else {
        return clear(s, tx);
    };
    let ready = art::dominant_for(s, &next).is_some();
    if s.hidden
        || crate::account::pending(s)
        || (ready && (!super::visible(s) || s.wheel.reduced.get()))
        || now >= until
        || next == old.as_str()
        || art::failed(s, &next)
        || art::dominant_for(s, old).is_none()
    {
        return clear(s, tx);
    }
    if matches!(s.controls.cover, Fading(..)) {
        return fade(s, tx);
    }
    if !ready && matches!(s.controls.cover, Waiting(..)) {
        return false;
    }
    let old = old.clone();
    s.controls.cover = if ready {
        tx.cancel_wake(WAKE);
        tx.wake_after(Duration::ZERO);
        Fading(old, Fade::start(tx))
    } else {
        // A single deadline bounds a stalled request.
        tx.wake_at_key(WAKE, until);
        Waiting(old, until)
    };
    true
}

fn fade(s: &mut State, tx: &mut Tx) -> bool {
    let Dissolve::Fading(_, fade) = &mut s.controls.cover else {
        return false;
    };
    fade.cover.step(false, (&*tx).into());
    fade.opacity.set(fade.cover.value());
    if !fade.cover.moving() {
        return clear(s, tx);
    }
    tx.wake_after(Duration::ZERO);
    false
}

fn clear(s: &mut State, tx: &mut Tx) -> bool {
    s.controls.cover = Dissolve::Idle;
    tx.cancel_wake(WAKE);
    true
}

pub(super) fn view(s: &State, track: &Track, side: f32) -> El {
    let radius = crate::ui::tokens::radius::cover(side);
    let tile = s.playing_cover(Some(track), side).radius(radius);
    let Dissolve::Fading(old, fade) = &s.controls.cover else {
        return tile;
    };
    if s.wheel.reduced.get() || art::dominant_for(s, old).is_none() {
        return tile;
    }
    let overlay = s.image(Some(old), side).radius(radius).absolute(0., 0.);
    tile.child(
        overlay
            .fill(rune::Color::TRANSPARENT)
            .key("bar-fade")
            .live_opacity(&fade.opacity),
    )
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn cover_waits_for_pixels_then_fades_without_rebuilding_and_releases_on_failure() {
    use std::time::Instant;

    use featherplay_controller::controller::UiEvent;
    use rune::{App, AppSpec, Env, Runtime, tooling::HeadlessScopeGuard};

    // Keep Rune's clock still until we deliver each worker result.
    fn deliver(rt: &mut Runtime<State>) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !art::perf_ready(&rt.state) {
            assert!(Instant::now() < deadline);
            std::thread::park_timeout(Duration::from_millis(2));
            rt.update(|s, _| {
                s.drain();
            });
            rt.frame(0.);
        }
    }

    let _scope = HeadlessScopeGuard::enter();
    let s = crate::probe::start("still-queue", true).unwrap();
    let size = (56., 56.);
    let mut spec = AppSpec::without_init("test", size, |s: &State, _| {
        view(s, s.current().unwrap(), 56.)
    });
    spec.poll = Some(|s, _, tx| poll(s, tx));
    let mut rt = App::new(spec)
        .with_state(s)
        .headless_runtime(size, Env::new(true, 1.));
    rt.check_live_only(false);
    rt.frame(0.);
    deliver(&mut rt);
    rt.state.settings.accent = featherplay_store::Accent::Cover;
    rt.state.update_theme();
    let before = rt.state.theme.accent;
    let field = art::current_field(&rt.state).unwrap().mean;
    let mut p = rt.state.player.clone().unwrap();
    p.current = Some(p.upcoming[0].clone());
    rt.update(|s, _| s.event(UiEvent::Player(p.clone())));
    rt.frame(0.);
    assert!(matches!(rt.state.controls.cover, Dissolve::Waiting(..)));
    rt.state.update_theme();
    assert_eq!(
        art::current_field(&rt.state).map(|f| f.mean),
        Some(field),
        "lost the backdrop while waiting"
    );
    assert_eq!(rt.state.theme.accent, before);
    deliver(&mut rt);
    rt.state.update_theme();
    assert!(art::current_field(&rt.state).is_some());
    let commits = rt.stats.commits;
    let opacity = |rt: &Runtime<State>| {
        let all = rt.elements();
        let old = all.iter().find(|e| e.key.as_deref() == Some("bar-fade"));
        old.unwrap().opacity
    };
    // The frame that decodes and uploads a sleeve can be late. That costs no
    // more of the fade than a frame on time.
    rt.frame(0.3);
    let first = opacity(&rt);
    assert!(first > 0.9 && first < 1., "{first}");
    rt.frame(0.12);
    let later = opacity(&rt);
    assert!((later - 0.243).abs() < 0.03, "{later}");
    assert_eq!(rt.stats.commits, commits);
    rt.frame(0.4);
    assert!(matches!(rt.state.controls.cover, Dissolve::Idle));
    assert!(rt.wake_deadline().is_none());

    p.current.as_mut().unwrap().thumbnail = Some("demo://missing-cover".into());
    rt.update(|s, _| s.event(UiEvent::Player(p)));
    rt.frame(0.);
    assert!(matches!(rt.state.controls.cover, Dissolve::Waiting(..)));
    deliver(&mut rt);
    assert!(art::failed(&rt.state, "demo://missing-cover"));
    rt.state.update_theme();
    assert!(art::current_field(&rt.state).is_none());
    let neutral = if rt.state.theme.dark {
        0xe6e6e6
    } else {
        0x3a3a3a
    };
    assert_eq!(rt.state.theme.accent, rune::Color::srgb(neutral));
    assert!(matches!(rt.state.controls.cover, Dissolve::Idle));
    assert!(rt.wake_deadline().is_none());
}

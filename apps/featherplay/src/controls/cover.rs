//! Keep the current cover mounted through a track change. Only the outgoing
//! sleeve fades, so a cache miss still starts the incoming request immediately.

use featherplay_core::model::Track;
use rune::{Beat, Easing, El, Sequence, Tx, WakeKey};

use crate::{State, art};

const WAKE: WakeKey = WakeKey::new(u64::from_be_bytes(*b"bar-art "));
const DURATION: f64 = 0.240;
const FADE: &[Beat] = &[
    Beat::new(0.),
    Beat::new(DURATION)
        .opacity(0.)
        .easing(Easing::cubic(0.25, 0.1, 0.25, 1.)),
];

#[derive(Default)]
pub(super) enum Dissolve {
    #[default]
    Idle,
    Clear,
    Start(String),
    Waiting(String, f64),
    Fading(String, f64),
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
        Waiting(url, until) | Fading(url, until) => (url, *until),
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
        return false;
    }
    if !ready && matches!(s.controls.cover, Waiting(..)) {
        return false;
    }
    // A single deadline bounds a stalled request. Once the image arrives,
    // Rune drives opacity without more view commits until we drop the layer.
    let due = if ready { now + DURATION } else { until };
    tx.wake_at_key(WAKE, due);
    s.controls.cover = if ready {
        Fading(old.clone(), due)
    } else {
        Waiting(old.clone(), due)
    };
    true
}

fn clear(s: &mut State, tx: &mut Tx) -> bool {
    s.controls.cover = Dissolve::Idle;
    tx.cancel_wake(WAKE);
    true
}

pub(super) fn view(s: &State, track: &Track) -> El {
    let tile = s.playing_cover(Some(track), 56.).radius(10.);
    let Dissolve::Fading(old, until) = &s.controls.cover else {
        return tile;
    };
    if s.wheel.reduced.get() || art::dominant_for(s, old).is_none() {
        return tile;
    }
    let overlay = s.image(Some(old), 56.).radius(10.).absolute(0., 0.);
    tile.child(
        overlay
            .fill(rune::Color::TRANSPARENT)
            .key(format!("bar-fade-{}", until.to_bits()))
            .sequence(Sequence::new(FADE)),
    )
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn cover_waits_for_pixels_then_fades_without_rebuilding_and_releases_on_failure() {
    use std::time::{Duration, Instant};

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
    let mut spec =
        AppSpec::without_init("test", size, |s: &State, _| view(s, s.current().unwrap()));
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
    rt.frame(0.12);
    let old = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref().is_some_and(|k| k.starts_with("bar-fade-")))
        .unwrap();
    assert!((old.opacity - 0.198).abs() < 0.03, "{}", old.opacity);
    assert_eq!(rt.stats.commits, commits);
    rt.frame(0.13);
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

//! Check 5: decoded artwork stays within 40 MiB while scrolling a long library
//! and a long queue, and going there and back.
//!
//! Note: `art.rs` keeps its internal `Artwork` cache (`entries` / `videos`)
//! private; this check drives 300 distinct cover URLs in both the library and
//! the queue and measures Rune's `ImageAtlas` (`resident_bytes`, `cpu_bytes`)
//! plus the decoded `Pixels` mounted in the element tree.
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use featherplay_controller::{
    catalog::Source,
    controller::QueueAction,
    fixtures::{FixtureSet, Fixtures},
};
use featherplay_core::model::Track;
use rune::{Runtime, tooling::HeadlessScopeGuard};

use super::super::switches;
use super::{STEP, counting_window, settle};
use crate::{Page, State, art, browse, scene};

const LIMIT_BYTES: usize = 40 * 1024 * 1024;
const LONG_LEN: usize = 300;

fn stretch_with_unique_covers(tracks: &mut Vec<Track>) {
    if tracks.is_empty() {
        return;
    }
    let base = tracks.clone();
    tracks.clear();
    for i in 0..LONG_LEN {
        let mut t = base[i % base.len()].clone();
        t.thumbnail = Some(format!("https://lh3.googleusercontent.com/perf-lib-{i}"));
        tracks.push(t);
    }
}

/// Fails when more than the limit is decoded, in the atlas or in the tree.
fn sample(rt: &Runtime<State>, seen: &mut HashSet<(u64, u64)>, site: &str) {
    let mut frame = HashSet::new();
    let mut mounted = 0;
    let nodes = rt.core().tree.nodes.iter();
    for pixels in nodes.filter_map(|n| n.vis.pixels.as_ref()) {
        let (w, h) = pixels.size();
        if w > 0 && h > 0 && frame.insert(pixels.signature()) {
            mounted += w as usize * h as usize * 4;
        }
    }
    seen.extend(frame);
    let atlas = rt.core().images.resident_bytes() as usize;
    assert!(
        atlas <= LIMIT_BYTES && mounted <= LIMIT_BYTES,
        "{site}: {atlas} bytes in the atlas, {mounted} mounted, limit {LIMIT_BYTES}"
    );
}

fn scroll(rt: &mut Runtime<State>, queue: bool, direction: f32, seen: &mut HashSet<(u64, u64)>) {
    let key = if queue {
        "queue-scroll".to_owned()
    } else {
        scene::list(&rt.state)
    };
    let (x, y) = rt.find(&key).unwrap_or_else(|| panic!("no {key}"));
    let height = rt.presented(&key).unwrap().0[3];
    for step in 0..10 {
        rt.wheel(x, y, direction * height * 0.8);
        rt.frame(STEP);
        // Let covers for the newly visible band finish decoding.
        let deadline = Instant::now() + Duration::from_secs(10);
        while !art::perf_ready(&rt.state) {
            assert!(Instant::now() < deadline, "covers stalled");
            std::thread::park_timeout(Duration::from_millis(1));
            rt.frame(STEP);
        }
        sample(rt, seen, &format!("{key} {direction} step {step}"));
    }
    rt.pointer_leave();
    settle(rt);
    sample(rt, seen, &format!("{key} {direction} settled"));
}

fn setup_long_library_and_queue() -> Runtime<State> {
    let covers_dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/controller/fixtures/demo/covers");
    assert!(covers_dir.is_dir(), "missing demo covers directory");
    // SAFETY: cargo-nextest runs each test in its own process, and no
    // background threads have been spawned in this test yet.
    unsafe {
        std::env::set_var("FEATHERPLAY_FIXTURE_COVERS", &covers_dir);
    }

    let mut state = super::super::start("queue", true).unwrap();
    let fixtures = Fixtures::load_set(FixtureSet::Recorded)
        .unwrap()
        .lengthened_by(stretch_with_unique_covers);
    state
        .transport
        .catalog
        .set(Source::Fixtures(Arc::new(fixtures)));
    state.event(featherplay_controller::controller::UiEvent::Account { signed_in: true });

    // Enqueue 300 tracks with distinct cover URLs into Up next.
    let Source::Fixtures(set) = state.transport.catalog.source() else {
        panic!("missing fixture source");
    };
    let mut queue_tracks = set.radio().unwrap();
    let base = queue_tracks.clone();
    queue_tracks.clear();
    for i in 0..LONG_LEN {
        let mut t = base[i % base.len()].clone();
        t.thumbnail = Some(format!("https://lh3.googleusercontent.com/perf-q-{i}"));
        queue_tracks.push(t);
    }
    assert!(state.edit_queue(
        QueueAction::PlayFrom {
            tracks: queue_tracks,
            start: 0,
            radio: false,
            from: featherplay_controller::controller::PlayingFrom::named("Long queue"),
        },
        state.source(),
    ));
    super::super::wait(&mut state, |s| {
        Ok(s.player
            .as_ref()
            .is_some_and(|p| p.audible && p.upcoming.len() + 1 == LONG_LEN))
    })
    .unwrap();
    state.send(featherplay_controller::controller::Action::Toggle);
    super::super::wait(&mut state, |s| {
        Ok(s.player.as_ref().is_some_and(|p| !p.playing))
    })
    .unwrap();

    // Open Liked songs (300 tracks with unique covers) alongside the 300-row queue.
    state.settings.queue_open = true;
    browse::library(&mut state);
    super::super::wait(&mut state, browse::perf_ready).unwrap();

    counting_window(state, (1600., 960.), true, 1.5)
}

/// Down and up, then down, away and up again: what a page keeps when it is
/// left does not show in a scroll there and back.
fn stays_within_40_mib(queue: bool) {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = setup_long_library_and_queue();
    let mut seen = HashSet::new();
    sample(&rt, &mut seen, "library and queue");
    scroll(&mut rt, queue, -1., &mut seen);
    scroll(&mut rt, queue, 1., &mut seen);
    scroll(&mut rt, queue, -1., &mut seen);
    for page in [Page::Home, Page::NowPlaying, Page::Settings, Page::Library] {
        switches::visit(&mut rt, page);
        settle(&mut rt);
        sample(&rt, &mut seen, &format!("visit {page:?}"));
    }
    scroll(&mut rt, queue, 1., &mut seen);
    assert!(seen.len() >= 15, "only {} covers decoded", seen.len());
    assert!(
        rt.core().images.resident_bytes() > 0,
        "nothing in the atlas"
    );
}

#[test]
fn a_long_library_stays_within_40_mib_decoded() {
    stays_within_40_mib(false);
}

#[test]
fn a_long_queue_stays_within_40_mib_decoded() {
    stays_within_40_mib(true);
}

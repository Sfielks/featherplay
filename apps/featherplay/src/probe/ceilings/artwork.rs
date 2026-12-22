//! Check 5: decoded artwork stays within 40 MiB while scrolling a long library
//! and a long queue, and going there and back.
//!
//! Note: `art.rs` keeps its internal `Artwork` cache (`entries` / `videos`)
//! private; this check drives 300 distinct cover URLs in both the library and
//! the queue and measures Rune's `ImageAtlas` (`resident_bytes`, `cpu_bytes`)
//! plus unique decoded `Pixels` mounted in the element tree.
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

struct ArtworkMonitor {
    peak_atlas_resident: usize,
    peak_atlas_cpu: usize,
    peak_tree_bytes: usize,
    unique_signatures: HashSet<(u64, u64)>,
}

impl ArtworkMonitor {
    fn new() -> Self {
        Self {
            peak_atlas_resident: 0,
            peak_atlas_cpu: 0,
            peak_tree_bytes: 0,
            unique_signatures: HashSet::new(),
        }
    }

    fn sample(&mut self, rt: &Runtime<State>, site: &str) {
        let resident = rt.core().images.resident_bytes() as usize;
        let cpu = rt.core().images.cpu_bytes();
        let mut frame_seen = HashSet::new();
        let mut tree_bytes = 0usize;
        for node in &rt.core().tree.nodes {
            if let Some(pixels) = node.vis.pixels.as_ref() {
                let (w, h) = pixels.size();
                if w > 0 && h > 0 {
                    let sig = pixels.signature();
                    self.unique_signatures.insert(sig);
                    if frame_seen.insert(sig) {
                        tree_bytes += w as usize * h as usize * 4;
                    }
                }
            }
        }
        self.peak_atlas_resident = self.peak_atlas_resident.max(resident);
        self.peak_atlas_cpu = self.peak_atlas_cpu.max(cpu);
        self.peak_tree_bytes = self.peak_tree_bytes.max(tree_bytes);

        assert!(
            resident <= LIMIT_BYTES,
            "{site}: atlas resident bytes {resident} exceeds 40 MiB ({LIMIT_BYTES})"
        );
        assert!(
            tree_bytes <= LIMIT_BYTES,
            "{site}: tree mounted pixels {tree_bytes} exceeds 40 MiB ({LIMIT_BYTES})"
        );
    }
}

fn scroll_one_way(
    rt: &mut Runtime<State>,
    scroll_key: &str,
    direction: f32,
    monitor: &mut ArtworkMonitor,
    label: &str,
) {
    let (x, y) = rt
        .find(scroll_key)
        .unwrap_or_else(|| panic!("{label}: missing scroll view {scroll_key}"));
    let height = rt.presented(scroll_key).unwrap().0[3];
    for step in 0..10 {
        rt.wheel(x, y, direction * height * 0.8);
        rt.frame(STEP);
        // Let covers for the newly visible band finish decoding.
        let deadline = Instant::now() + Duration::from_secs(10);
        while !art::perf_ready(&rt.state) {
            assert!(Instant::now() < deadline, "{label}: covers stalled");
            std::thread::park_timeout(Duration::from_millis(1));
            rt.frame(STEP);
        }
        monitor.sample(rt, &format!("{label} dir={direction} step={step}"));
    }
    rt.pointer_leave();
    settle(rt);
    monitor.sample(rt, &format!("{label} dir={direction} settled"));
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

#[allow(
    clippy::print_stderr,
    reason = "report measured counts to the test runner"
)]
fn finish_monitor(monitor: &ArtworkMonitor, label: &str) {
    eprintln!(
        "artwork[{label}]: unique_decoded={}, peak_atlas_resident={} B ({:.2} MiB), peak_atlas_cpu={} B ({:.2} MiB), peak_tree_pixels={} B ({:.2} MiB), limit={} MiB",
        monitor.unique_signatures.len(),
        monitor.peak_atlas_resident,
        monitor.peak_atlas_resident as f64 / (1024. * 1024.),
        monitor.peak_atlas_cpu,
        monitor.peak_atlas_cpu as f64 / (1024. * 1024.),
        monitor.peak_tree_bytes,
        monitor.peak_tree_bytes as f64 / (1024. * 1024.),
        LIMIT_BYTES / (1024 * 1024),
    );
    assert!(
        monitor.unique_signatures.len() >= 15,
        "{label}: expected many covers decoded while scrolling, saw only {}",
        monitor.unique_signatures.len()
    );
    assert!(
        monitor.peak_atlas_resident > 0,
        "{label}: atlas reported 0 resident bytes"
    );
}

fn scroll_key(rt: &Runtime<State>, queue_side: bool) -> String {
    if queue_side {
        "queue-scroll".to_owned()
    } else {
        scene::list(&rt.state)
    }
}

fn run_down_and_up(queue_side: bool, label: &str) {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = setup_long_library_and_queue();
    let mut monitor = ArtworkMonitor::new();
    monitor.sample(&rt, &format!("{label}: initial library + queue"));

    let key = scroll_key(&rt, queue_side);
    scroll_one_way(&mut rt, &key, -1., &mut monitor, &format!("{label} down"));
    scroll_one_way(&mut rt, &key, 1., &mut monitor, &format!("{label} up"));
    finish_monitor(&monitor, label);
}

fn run_away_and_back(queue_side: bool, label: &str) {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = setup_long_library_and_queue();
    let mut monitor = ArtworkMonitor::new();
    monitor.sample(&rt, &format!("{label}: initial library + queue"));

    let key = scroll_key(&rt, queue_side);
    scroll_one_way(&mut rt, &key, -1., &mut monitor, &format!("{label} before"));

    // Go away (Home, NowPlaying, Settings) and back to Library + Queue.
    for page in [Page::Home, Page::NowPlaying, Page::Settings, Page::Library] {
        switches::visit(&mut rt, page);
        settle(&mut rt);
        monitor.sample(&rt, &format!("{label}: visit {page:?}"));
    }

    let key = scroll_key(&rt, queue_side);
    scroll_one_way(&mut rt, &key, 1., &mut monitor, &format!("{label} after"));
    finish_monitor(&monitor, label);
}

#[test]
fn long_library_scroll_down_and_up_stays_within_40_mib_decoded() {
    run_down_and_up(false, "library_sweep");
}

#[test]
fn long_queue_scroll_down_and_up_stays_within_40_mib_decoded() {
    run_down_and_up(true, "queue_sweep");
}

#[test]
fn long_library_away_and_back_stays_within_40_mib_decoded() {
    run_away_and_back(false, "library_return");
}

#[test]
fn long_queue_away_and_back_stays_within_40_mib_decoded() {
    run_away_and_back(true, "queue_return");
}

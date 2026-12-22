//! Rendering at 3840 × 2160, 150% scaling. Headless Rune builds the real
//! paint instances but has no swapchain to report presented pixel damage.
use std::time::{Duration, Instant};

use featherplay_controller::controller::QueueAction;
use featherplay_platform::{memory, thread};
use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

use crate::{State, art, queue::ROW, shell};

const STEP: f64 = 1. / 60.;

pub(super) fn window(state: State) -> Runtime<State> {
    let mut rt = shell::app(state).headless_runtime((2560., 1440.), Env::new(true, 1.5));
    // Exclude the debug-only self-check commits for live_only handlers.
    rt.check_live_only(false);
    rt.frame(0.);
    settle(&mut rt);
    assert!(art::accent(&rt.state).is_some(), "missing demo cover");
    rt
}

pub(super) fn settle(rt: &mut Runtime<State>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut frames = 0;
    loop {
        let before = rt.stats.commits;
        let moving = rt.frame(STEP);
        assert!(rt.panic_report().is_none() && !rt.state.quit);
        assert!(
            Instant::now() < deadline,
            "timed out settling {:?}",
            rt.state.page
        );
        // Fixture decoding runs on worker threads. Keep polling while covers
        // arrive, then bound the remaining motion using only Rune's clock.
        if !art::perf_ready(&rt.state) {
            std::thread::park_timeout(Duration::from_millis(2));
            continue;
        }
        if !moving && rt.stats.commits == before && rt.wake_deadline().is_none() {
            return;
        }
        frames += 1;
        assert!(
            frames <= 120,
            "still active after two seconds, next wake {:?}",
            rt.next_wake()
        );
    }
}

fn assert_idle(rt: &mut Runtime<State>) {
    let position = rt.state.position_ms;
    assert!(position > 0 && !rt.state.player.as_ref().unwrap().playing);
    assert!(rt.find("seek").is_some());
    let commits = rt.stats.commits;
    for frame in 1..=100 {
        assert!(!rt.frame(STEP), "animation on idle frame {frame}");
        assert_eq!(rt.wake_deadline(), None, "wake on idle frame {frame}");
        assert_eq!(rt.stats.commits, commits, "new view on idle frame {frame}");
        assert_eq!(
            rt.frame_cache_counts().paint_misses,
            0,
            "fresh paint on idle frame {frame}"
        );
        assert_eq!(rt.state.position_ms, position);
    }
    assert!(rt.panic_report().is_none() && !rt.state.quit);
    check_memory(150);
}

// Keep the 150 MiB private-memory limit. This measures the test process
// including its controller and decoders, without a desktop swapchain.
#[allow(
    clippy::print_stderr,
    reason = "report the measured gate to the test runner"
)]
fn check_memory(limit_mib: u64) {
    let bytes = memory::private_bytes();
    eprintln!("4K probe private bytes: {bytes}");
    if cfg!(all(windows, target_arch = "x86_64")) {
        assert!(
            (1..=limit_mib * 1024 * 1024).contains(&bytes),
            "{bytes} private bytes, limit {limit_mib} MiB"
        );
    }
}

#[test]
fn paused_now_playing_stops_drawing() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(super::start("now-playing", true).unwrap());
    assert!(rt.find("now-playing-page").is_some());
    assert_idle(&mut rt);

    // Drive the same visibility transition as the tray. Keep the 4K runtime
    // alive while the controller decodes all six songs in the demo queue.
    use featherplay_controller::controller::Action;
    rt.state.desktop.hidden = true;
    rt.frame(STEP);
    assert!(rt.state.hidden);
    check_memory(80);
    for song in 0..6 {
        let before = rt.state.current().unwrap().id.clone();
        let action = if song == 0 {
            Action::Toggle
        } else {
            Action::Next
        };
        assert!(rt.state.send(action));
        super::wait(&mut rt.state, |s| {
            Ok(s.player.as_ref().is_some_and(|p| p.audible && p.playing)
                && s.current().is_some_and(|t| song == 0 || t.id != before))
        })
        .unwrap();
        rt.frame(STEP);
        assert!(rt.state.hidden);
        check_memory(80);
    }
    rt.state.desktop.hidden = false;
    rt.frame(STEP);
    assert!(!rt.state.hidden && rt.find("now-playing-page").is_some());
}

fn check_rows(rt: &Runtime<State>) {
    let ([_, top, _, height], _) = rt.presented("queue-scroll").unwrap();
    let mut mounted = 0;
    let mut visible = 0;
    for row in rt.elements() {
        if !row
            .key
            .as_deref()
            .is_some_and(|key| key.starts_with("upcoming-"))
        {
            continue;
        }
        mounted += 1;
        let [_, y, _, h] = row.rect;
        if y + h > top && y < top + height {
            visible += 1;
        }
    }
    // At most one extra viewport on either side while
    // scrolling, and a partial row at each edge.
    let limit = 3 * (height / ROW).ceil() as usize + 2;
    assert!(
        mounted <= limit,
        "{mounted} queue rows mounted, limit {limit}"
    );
    // At the top, the source, options and current track precede the list.
    // Allow a clipped row at either edge of the remaining viewport.
    let ([_, list_top, _, _], _) = rt.presented("queue-rows").unwrap();
    let available = top + height - top.max(list_top);
    assert!(
        visible > 0 && (visible + 2) as f32 * ROW >= available,
        "only {visible} queue rows visible in {available} points, {mounted} mounted"
    );
}

pub(super) fn long_queue() -> State {
    let mut s = super::start("queue", true).unwrap();
    let player = s.player.as_ref().unwrap();
    assert!((1..300).contains(&player.upcoming.len()));
    let tracks = player
        .upcoming
        .iter()
        .cycle()
        .take(300 - player.upcoming.len())
        .cloned()
        .collect();
    assert!(s.edit_queue(QueueAction::Enqueue(tracks), s.source()));
    super::wait(&mut s, |s| {
        Ok(s.player.as_ref().unwrap().upcoming.len() == 300)
    })
    .unwrap();

    s
}

#[test]
#[allow(
    clippy::print_stderr,
    reason = "record scroll cost in the performance log"
)]
fn scrolling_a_long_queue_keeps_only_the_nearby_rows_mounted() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(long_queue());
    let (x, y) = rt.find("queue-scroll").unwrap();
    let height = rt.presented("queue-scroll").unwrap().0[3];
    assert!(rt.find("upcoming-0").is_some());
    check_rows(&rt);
    let mut cpu = Duration::ZERO;
    for direction in [-1., 1.] {
        // Windows reports CPU in coarse steps. Measure a whole sweep,
        // including the visible-row checks, as a diagnostic.
        let start = thread::cpu_time();
        for _ in 0..8 {
            rt.wheel(x, y, direction * height * 0.75);
            rt.frame(STEP);
            check_rows(&rt);
        }
        if let (Some(start), Some(end)) = (start, thread::cpu_time()) {
            cpu += end.saturating_sub(start);
        }
        check_memory(150);
        rt.pointer_leave();
        settle(&mut rt);
        check_rows(&rt);
        let offset = rt.scroll_offset_f64("queue-scroll").unwrap().1;
        if direction < 0. {
            assert!(
                offset > 3. * f64::from(height),
                "only scrolled {offset} points"
            );
            assert!(rt.find("upcoming-0").is_none());
        } else {
            assert!(
                offset.abs() < 1.,
                "failed to return to the top, offset {offset}"
            );
            assert!(rt.find("upcoming-0").is_some());
        }
    }
    eprintln!("4K queue, CPU time for 16 scroll steps: {cpu:?}");
    assert_idle(&mut rt);
}

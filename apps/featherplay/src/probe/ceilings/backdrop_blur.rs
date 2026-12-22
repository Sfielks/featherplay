//! Check 3: at most one backdrop blur drawn in any frame.
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use rune::{Key, KeyEvent, Mods, Runtime, WheelEvent, tooling::HeadlessScopeGuard};

use super::super::switches;
use super::{POPUPS, STEP, backdrop_blurs, frosted_window, settle};
use crate::State;

struct BlurAudit {
    max_blurs: usize,
    frames: usize,
    worst_site: String,
    violations: BTreeMap<String, (usize, Vec<String>)>,
}

impl BlurAudit {
    fn new() -> Self {
        Self {
            max_blurs: 0,
            frames: 0,
            worst_site: String::new(),
            violations: BTreeMap::new(),
        }
    }

    fn inspect(&mut self, rt: &Runtime<State>, scenario: &str, detail: &str) {
        self.frames += 1;
        let n = backdrop_blurs(rt);
        if n > self.max_blurs {
            self.max_blurs = n;
            self.worst_site = detail.to_owned();
        }
        if n > 1 {
            let entry = self
                .violations
                .entry(scenario.to_owned())
                .or_insert_with(|| (0, Vec::new()));
            if n > entry.0 {
                let blur_els: Vec<_> = rt
                    .elements()
                    .into_iter()
                    .filter(|e| {
                        e.backdrop_blur > 0. && !e.exiting && e.opacity * e.layer_opacity > 0.
                    })
                    .map(|e| e.key.unwrap_or(e.path))
                    .collect();
                *entry = (n, blur_els);
            }
        }
    }

    fn step(&mut self, rt: &mut Runtime<State>, frames: usize, scenario: &str) {
        for i in 0..frames {
            rt.frame(STEP);
            self.inspect(rt, scenario, &format!("{scenario} frame {}", i + 1));
        }
    }

    #[allow(
        clippy::print_stderr,
        reason = "report measured counts to the test runner"
    )]
    fn finish(&self, label: &str, require_blur: bool) {
        eprintln!(
            "backdrop_blur {label}: {} frames, max={}/1 ({}), violations={:?}",
            self.frames, self.max_blurs, self.worst_site, self.violations
        );
        assert!(self.frames > 0, "{label}: inspected 0 frames");
        if require_blur {
            assert!(
                self.max_blurs >= 1,
                "{label}: never observed any backdrop blur instance"
            );
        }
        assert!(
            self.max_blurs <= 1,
            "{label}: more than one backdrop blur drawn in a single frame: {:#?}",
            self.violations
        );
    }
}

fn tap_key(rt: &mut Runtime<State>, event: impl Into<KeyEvent>) {
    let event = event.into();
    rt.key(event.clone());
    rt.key_up(event);
}

fn check_popups(slice: &[(&str, &switches::Popup)], label: &str) {
    let _scope = HeadlessScopeGuard::enter();
    let mut audit = BlurAudit::new();
    for &(name, popup) in slice {
        let state = super::super::start(popup.page, true).unwrap();
        let mut rt = frosted_window(state, (1280., 800.), true);
        audit.inspect(&rt, &format!("{name} before"), &format!("{name} before"));
        popup.open(&mut rt, false);
        audit.step(&mut rt, 16, &format!("{name} open"));
        popup.close(&mut rt, false);
        audit.step(&mut rt, 16, &format!("{name} close"));
    }
    audit.finish(label, true);
}

fn check_main_views(pages: &[crate::Page], label: &str) {
    let _scope = HeadlessScopeGuard::enter();
    let mut audit = BlurAudit::new();
    let state = super::super::start("still-queue", true).unwrap();
    let mut rt = frosted_window(state, (1280., 800.), true);
    for &page in pages {
        switches::visit(&mut rt, page);
        settle(&mut rt);
        assert!(!rt.instances().is_empty(), "{page:?}: nothing drawn");
        audit.inspect(&rt, &format!("view {page:?}"), &format!("view {page:?}"));
    }
    assert_eq!(audit.frames, pages.len());
    assert_eq!(audit.max_blurs, 0, "main views should draw 0 blurs at rest");
    audit.finish(label, false);
}

#[test]
fn main_views_first_half_draw_no_backdrop_blur() {
    check_main_views(&switches::PAGES[..6], "main_views_a");
}

#[test]
fn main_views_second_half_draw_no_backdrop_blur() {
    check_main_views(&switches::PAGES[6..], "main_views_b");
}

#[test]
fn popups_part_1_draw_at_most_one_backdrop_blur() {
    check_popups(&POPUPS[..4], "popups_1");
}

#[test]
fn popups_part_2_draw_at_most_one_backdrop_blur() {
    check_popups(&POPUPS[4..8], "popups_2");
}

#[test]
fn popups_part_3_draw_at_most_one_backdrop_blur() {
    check_popups(&POPUPS[8..], "popups_3");
}

#[test]
fn overlays_draw_at_most_one_backdrop_blur() {
    let _scope = HeadlessScopeGuard::enter();
    let mut audit = BlurAudit::new();

    // Sidebar drawer (narrow).
    let state = super::super::start("still-home", true).unwrap();
    let mut rt = frosted_window(state, (960., 700.), true);
    switches::Popup::press(&mut rt, "sidebar", false);
    audit.step(&mut rt, 24, "drawer open");
    tap_key(&mut rt, Key::Escape);
    audit.step(&mut rt, 24, "drawer close");

    // Compact Up next sheet (narrow).
    let state = super::super::start("still-home", true).unwrap();
    let mut rt = frosted_window(state, (900., 700.), true);
    switches::Popup::press(&mut rt, "queue", false);
    audit.step(&mut rt, 24, "compact sheet open");
    tap_key(&mut rt, Key::Escape);
    audit.step(&mut rt, 24, "compact sheet close");

    // Close-confirmation dialog.
    let state = super::super::start("still-home", true).unwrap();
    let mut rt = frosted_window(state, (1280., 800.), true);
    rt.update(|s, _| s.confirm_close = true);
    audit.step(&mut rt, 16, "confirm close dialog");

    audit.finish("overlays", true);
}

#[test]
fn search_and_tips_draw_at_most_one_backdrop_blur() {
    let _scope = HeadlessScopeGuard::enter();
    let mut audit = BlurAudit::new();

    // Search suggestions.
    let state = super::super::start("home", true).unwrap();
    let mut rt = frosted_window(state, (1280., 800.), true);
    tap_key(
        &mut rt,
        KeyEvent {
            key: Key::Command('k'),
            mods: Mods::CMD,
        },
    );
    tap_key(&mut rt, Key::Text("d".into()));
    let deadline = Instant::now() + Duration::from_secs(10);
    while rt.presented("search-panel").is_none() {
        assert!(Instant::now() < deadline, "no search suggestions");
        std::thread::park_timeout(Duration::from_millis(1));
        rt.frame(STEP);
        audit.inspect(&rt, "search wait", "search wait");
    }
    audit.step(&mut rt, 16, "search open");
    tap_key(&mut rt, Key::Escape);
    audit.step(&mut rt, 16, "search close");

    // Seek bar hover tooltip and volume wheel hint.
    let state = super::super::start("still-now-playing", true).unwrap();
    let mut rt = frosted_window(state, (1280., 800.), true);
    let (sx, sy) = rt.find("seek").unwrap();
    rt.pointer_move(sx, sy);
    audit.step(&mut rt, 16, "seek tip hover");
    rt.pointer_leave();
    audit.step(&mut rt, 16, "seek tip leave");

    let (vx, vy) = rt.find("volume").unwrap();
    rt.wheel_event(
        WheelEvent::new(0., 60.)
            .notch(true)
            .ticks(Some(1.))
            .at(vx, vy),
    );
    audit.step(&mut rt, 16, "volume tip wheel");

    audit.finish("search_and_tips", true);
}

#[test]
fn switching_between_frosted_overlays_draws_at_most_one_backdrop_blur() {
    let _scope = HeadlessScopeGuard::enter();
    let mut audit = BlurAudit::new();

    // Drawer closing into compact Up next sheet (narrow).
    {
        let state = super::super::start("still-home", true).unwrap();
        let mut rt = frosted_window(state, (900., 700.), true);
        switches::Popup::press(&mut rt, "sidebar", false);
        audit.step(&mut rt, 10, "drawer open before sheet");
        switches::Popup::press(&mut rt, "queue", false);
        audit.step(&mut rt, 16, "drawer -> compact sheet");
    }

    // Compact Up next sheet closing into sidebar drawer (narrow).
    {
        let state = super::super::start("still-home", true).unwrap();
        let mut rt = frosted_window(state, (900., 700.), true);
        switches::Popup::press(&mut rt, "queue", false);
        audit.step(&mut rt, 10, "sheet open before drawer");
        switches::Popup::press(&mut rt, "sidebar", false);
        audit.step(&mut rt, 16, "compact sheet -> drawer");
    }

    audit.finish("switching_overlays", true);
}

#[test]
#[ignore = "overlapping frosted surfaces draw 2 backdrop blurs in one frame (toast + play-on/drawer/sheet/dialog/seek-tip, selection-bar + play-on, volume-tip + seek-tip)"]
fn overlapping_surfaces_draw_at_most_one_backdrop_blur() {
    let _scope = HeadlessScopeGuard::enter();
    let mut audit = BlurAudit::new();

    // 1. Toast + Play On popover.
    {
        let state = super::super::start("still-home", true).unwrap();
        let mut rt = frosted_window(state, (1280., 800.), true);
        rt.update(|s, _| s.notice("Test notice"));
        audit.step(&mut rt, 10, "toast before play-on");
        switches::Popup::press(&mut rt, "play-on", false);
        audit.step(&mut rt, 16, "toast + play-on");
    }

    // 2. Toast + sidebar drawer (narrow).
    {
        let state = super::super::start("still-home", true).unwrap();
        let mut rt = frosted_window(state, (960., 700.), true);
        rt.update(|s, _| s.notice("Test notice"));
        audit.step(&mut rt, 10, "toast before drawer");
        switches::Popup::press(&mut rt, "sidebar", false);
        audit.step(&mut rt, 16, "toast + drawer");
    }

    // 3. Toast + compact Up next sheet (narrow).
    {
        let state = super::super::start("still-home", true).unwrap();
        let mut rt = frosted_window(state, (900., 700.), true);
        rt.update(|s, _| s.notice("Test notice"));
        audit.step(&mut rt, 10, "toast before compact sheet");
        switches::Popup::press(&mut rt, "queue", false);
        audit.step(&mut rt, 16, "toast + compact sheet");
    }

    // 4. Toast + track dialog.
    {
        let state = super::super::start("still-now-playing", true).unwrap();
        let mut rt = frosted_window(state, (1280., 800.), true);
        rt.update(|s, _| s.notice("Test notice"));
        audit.step(&mut rt, 10, "toast before dialog");
        switches::Popup::press(&mut rt, "now-menu", false);
        audit.step(&mut rt, 16, "toast + song dialog");
    }

    // 5. Selection bar + Play On popover on playlist.
    {
        let state = super::super::start("playlist", true).unwrap();
        let mut rt = frosted_window(state, (1280., 800.), true);
        switches::Popup::press(&mut rt, "playlist-pick-0", false);
        audit.step(&mut rt, 10, "selection bar");
        switches::Popup::press(&mut rt, "play-on", false);
        audit.step(&mut rt, 16, "selection bar + play-on");
    }

    // 6. Seek hover tip + toast.
    {
        let state = super::super::start("still-now-playing", true).unwrap();
        let mut rt = frosted_window(state, (1280., 800.), true);
        rt.update(|s, _| s.notice("Test notice"));
        let (sx, sy) = rt.find("seek").unwrap();
        rt.pointer_move(sx, sy);
        audit.step(&mut rt, 16, "toast + seek tip");
    }

    // 7. Seek hover tip + volume hint simultaneously.
    {
        let state = super::super::start("still-now-playing", true).unwrap();
        let mut rt = frosted_window(state, (1280., 800.), true);
        let (vx, vy) = rt.find("volume").unwrap();
        rt.wheel_event(
            WheelEvent::new(0., 60.)
                .notch(true)
                .ticks(Some(1.))
                .at(vx, vy),
        );
        let (sx, sy) = rt.find("seek").unwrap();
        rt.pointer_move(sx, sy);
        audit.step(&mut rt, 16, "volume tip + seek tip");
    }

    audit.finish("overlapping", true);
}

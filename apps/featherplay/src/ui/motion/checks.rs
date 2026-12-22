use std::path::Path;

use super::{FIRST, Motion, REST, Tick};

/// Steps one movement a frame at a time.
#[derive(Default)]
struct Clock {
    motion: Motion,
    now: f64,
    frame: u64,
}

impl Clock {
    fn frame(&mut self, open: bool, dt: f64) -> f32 {
        self.now += dt;
        self.frame += 1;
        self.poll(open);
        self.motion.value()
    }

    fn poll(&mut self, open: bool) {
        let (now, frame) = (self.now, self.frame);
        self.motion.step(open, Tick { now, frame });
    }
}

#[test]
fn a_late_first_frame_shows_one_small_step_and_later_ones_keep_time() {
    let mut prompt = Clock::default();
    prompt.frame(true, 0.);
    let small = prompt.frame(true, FIRST);
    for late in [0.1, 0.25] {
        let mut c = Clock::default();
        c.frame(true, 0.);
        // Rune can poll a long frame in several steps.
        c.now += late / 2.;
        c.frame += 1;
        c.poll(true);
        c.now += late / 2.;
        c.poll(true);
        assert!((c.motion.value() - small).abs() < 1e-5, "{late}: ate it");
        let mut even = prompt.motion.value();
        let mut steady = Clock { ..prompt };
        for _ in 0..(late * 1000.) as usize {
            even = steady.frame(true, 0.001);
        }
        assert!(
            (c.frame(true, late) - even).abs() < 1e-3,
            "{late}: fell behind"
        );
        prompt.motion = Motion::default();
        prompt.frame(true, 0.);
        prompt.frame(true, FIRST);
    }
}

/// Thousands of changes of mind at random moments, with random frames. The
/// sequence is fixed, so a failure comes back.
#[test]
fn a_movement_never_jumps_overshoots_or_outlives_its_deadline() {
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut c = Clock::default();
    let mut open = false;
    for turn in 0..5_000 {
        open = !open;
        let before = c.motion;
        c.frame(open, random() * 0.05);
        assert_eq!(c.motion.value, before.value, "{turn}: moved on turning");
        assert_eq!(c.motion.speed, before.speed, "{turn}: lost its speed");
        let until = if random() < 0.1 { 1. } else { random() * 0.4 };
        let (mut spent, mut first) = (0., true);
        while spent < until {
            let dt = match random() {
                r if r < 0.02 => 0.25,
                r if r < 0.05 => 0.1,
                r => 0.001 + r * 0.03,
            };
            let last = c.motion;
            c.frame(open, dt);
            let moved = if first { dt.min(FIRST) } else { dt };
            spent += moved;
            first = false;
            let (value, speed) = (c.motion.value, c.motion.speed);
            assert!((0. ..=1.).contains(&value), "{turn}: went to {value}");
            // No faster than the spring from end to end, within its rounding.
            let step = (value - last.value).abs();
            assert!(
                f64::from(step) <= 7.5 * moved + 1e-3,
                "{turn}: jumped {step}"
            );
            let push = (speed - last.speed).abs();
            assert!(
                f64::from(push) <= 700. * moved + 0.05,
                "{turn}: kicked {push}"
            );
            if spent >= REST {
                assert!(!c.motion.moving(), "{turn}: outlived its deadline");
                assert_eq!(c.motion.open(), open);
            }
        }
    }
}

/// Views that open a native window without passing through `still`, and how
/// many windows there are.
fn unstill(sources: &[(String, String)]) -> (Vec<String>, usize) {
    let (mut bad, mut windows) = (Vec::new(), 0);
    for (file, text) in sources {
        // A module that only the tests declare.
        let stem = Path::new(file).file_stem().unwrap().to_str().unwrap();
        let declared = format!("mod {stem};");
        let only_tests = sources.iter().any(|(_, text)| {
            text.split_once(&declared).is_some_and(|(before, _)| {
                let line = before.trim_end_matches("pub(crate) ").trim_end();
                let line = line.rsplit('\n').next().unwrap();
                line.starts_with("#[cfg(test") || line.starts_with("#[cfg(all(test")
            })
        });
        if only_tests {
            continue;
        }
        for kind in ["OverlaySpec", "AppSpec", "WindowSpec"] {
            for (at, _) in text.match_indices(kind) {
                let (before, call) = (&text[..at], &text[at + kind.len()..]);
                // A longer name, an import, or a test in the same file.
                let named = before.ends_with(|c: char| c.is_alphanumeric() || c == '_');
                let (item, test) = top_level_item(before);
                if named || item.starts_with("use ") || test {
                    continue;
                }
                // `AppSpec { ..AppSpec::without_init(view) }`, and a window
                // made from an app that is counted by itself.
                let call = call.trim_start_matches("::<State>");
                if call.starts_with(" {") || call.starts_with("::from_app(") {
                    continue;
                }
                windows += 1;
                let view = last_argument(call);
                if !view.is_some_and(|name| ends_still(text, name)) {
                    bad.push(format!("{file}: {kind} with {view:?}"));
                }
            }
        }
    }
    (bad, windows)
}

/// The item without an indent that `before` ends in, and its attributes.
fn top_level_item(before: &str) -> (&str, bool) {
    let mut start = before.len();
    for line in before.split_inclusive('\n').rev() {
        start -= line.len();
        if line.starts_with(|c: char| c.is_ascii_lowercase()) {
            break;
        }
    }
    let above = before[..start].lines().rev();
    let test = above
        .take_while(|line| line.starts_with("#["))
        .any(|line| line.contains("test"));
    (&before[start..], test)
}

/// The name passed last to the call at the start of `call`.
fn last_argument(call: &str) -> Option<&str> {
    let open = call.find('(')?;
    let mut depth = 0;
    let end = call.char_indices().skip(open).find_map(|(i, c)| {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        (depth == 0).then_some(i)
    })?;
    let name = call[open + 1..end].trim().trim_end_matches(',');
    let name = name.rsplit(',').next()?.trim();
    name.chars()
        .all(|c| c.is_alphanumeric() || c == '_')
        .then_some(name)
}

/// Whether all that `fn name` gives back is empty or passed through `still`.
fn ends_still(text: &str, name: &str) -> bool {
    let Some((_, body)) = text.split_once(&format!("\nfn {name}(")) else {
        return false;
    };
    let body = &body[..body.find("\n}\n").unwrap_or(body.len())];
    let still = |value: &str| {
        let path = value
            .trim_start_matches("crate::")
            .trim_start_matches("ui::");
        path.starts_with("motion::still(")
    };
    let early = body
        .match_indices("return ")
        .all(|(i, _)| body[i + 7..].starts_with("el();") || still(&body[i + 7..]));
    let last = body.lines().rfind(|line| {
        line.strip_prefix("    ")
            .is_some_and(|l| l.starts_with(|c: char| c.is_alphabetic()))
    });
    early && last.is_some_and(|line| still(line.trim()))
}

fn read(dir: &Path, into: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            read(&path, into);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).unwrap().replace('\r', "");
            into.push((path.display().to_string(), text));
        }
    }
}

/// The small windows are not built with the probe, so this reads the source.
#[test]
fn every_native_window_goes_through_still() {
    let mut sources = Vec::new();
    read(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut sources,
    );
    // This file names them all.
    sources.retain(|(file, _)| !file.ends_with("checks.rs"));
    let (bad, windows) = unstill(&sources);
    assert!(bad.is_empty(), "not still: {bad:#?}");
    assert_eq!(
        windows, 5,
        "the player, mini player, desktop lyrics, quick search and the preview of the lyrics"
    );

    // Take it away from one window at a time.
    let mut caught = 0;
    for i in 0..sources.len() {
        let whole = sources[i].1.clone();
        if whole.contains("motion::still(") {
            sources[i].1 = whole.replace("motion::still(", "(");
            caught += unstill(&sources).0.len();
            sources[i].1 = whole;
        }
    }
    assert_eq!(caught, 5);
}

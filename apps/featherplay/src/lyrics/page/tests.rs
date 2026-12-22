use rune::tooling::HeadlessScopeGuard;
use rune::{KeyEvent, Runtime};

use super::plan::{Item, What, plan};
use super::preview::{Preview, body, runtime, state};
use super::sets::{Share, Turn};
use super::travel::Trips;
use super::*;
use crate::ui::motion::Tick;

/// Rows of a line, `max` letters wide, with every letter half an em.
fn rows(text: &str, max: f32) -> Vec<&str> {
    let width = |s: &str| s.chars().count() as f32 * 0.5;
    let atoms = breaks::atoms(text, std::iter::empty(), width);
    let rows = breaks::rows(text, &atoms, 0.5, max * 0.5);
    rows.into_iter().map(|r| &text[r]).collect()
}

#[test]
fn rows_are_few_and_even_and_break_where_the_voice_does() {
    for (max, want) in [
        (24., "She keeps it locked|up in her pale heart"),
        // After the pause, though the rows are less even.
        (22., "Wait for it,|it’s all she ever knew"),
        // No row ends on a tiny word, and none holds the last one alone.
        (20., "Down by the river|and over the hill"),
        (30., "Running through the|railway yard tonight"),
        (60., "One row is enough for this"),
        // Signs that can't begin or end a row stay with their neighbour.
        (6., "港の「灯り|」が揺れている"),
        (10., "너의 노래를|듣고 있어"),
        (13., "والقمر يمشي|معي إلى البيت"),
        // Longer than a row by itself.
        (10., "so|supercali|fragilist|ic"),
    ] {
        let joined = want.replace('|', if want.contains('港') { "" } else { " " });
        let joined = joined.replace("supercali fragilist ic", "supercalifragilistic");
        let found = rows(&joined, max);
        if want.contains('港') {
            assert!(
                found.len() == 3 && found.iter().all(|r| !r.starts_with('」')),
                "{found:?}"
            );
            assert!(found.iter().all(|r| !r.ends_with('「')), "{found:?}");
            assert_eq!(found.concat(), joined);
        } else if want.starts_with("so|") {
            assert!(found.iter().all(|r| r.len() <= 10), "{found:?}");
            assert_eq!(found[1..].concat(), "supercalifragilistic");
        } else {
            assert_eq!(found, want.split('|').collect::<Vec<_>>());
        }
    }
}

/// Lines as (start, end of the voice).
type Song = &'static [(f64, f64)];

#[test]
fn the_page_arrives_with_the_voice_and_never_hurries() {
    let calm: Song = &[
        (1000., 3000.),
        (4000., 6500.),
        (7000., 9000.),
        (9100., 12_000.),
    ];
    let quick: Song = &[
        (6000., 7900.),
        (7900., 8520.),
        (8520., 9500.),
        (9520., 11_600.),
        (11_620., 12_100.),
        (12_160., 13_000.),
        (13_120., 14_600.),
        (14_620., 15_100.),
        (15_120., 15_800.),
        (15_880., 17_300.),
    ];
    let over: Song = &[
        (1000., 4000.),
        (3200., 6000.),
        (6100., 8000.),
        (8050., 8400.),
    ];
    for (song, by_word) in [
        (calm, true),
        (calm, false),
        (quick, true),
        (quick, false),
        (over, true),
    ] {
        let items: Vec<_> = song
            .iter()
            .enumerate()
            .map(|(i, &(start, end))| Item {
                what: What::Line(i),
                start,
                end: by_word.then_some(end),
            })
            .collect();
        let stops = plan(&items, by_word);
        // Walk the plan as the page does, 100 points a line.
        let mut trips = Trips::default();
        let (mut last, mut stayed) = (f64::MIN, false);
        for (i, stop) in stops.iter().enumerate().skip(1) {
            let (start, _) = song[i];
            assert!(stop.enter <= start, "line {i} lights up late");
            if stop.stay {
                assert!(!stayed, "line {i}: two in a row stand still");
                stayed = true;
                continue;
            }
            assert!(stop.by - last >= 900., "line {i}: two moves within 0.9 s");
            (last, stayed) = (stop.by, false);
            let to = i as f64 * 100.;
            trips.go(stop.go, stop.by - stop.go, trips.target().unwrap_or(0.), to);
            assert_eq!(trips.place(stop.by), Some(to));
            if by_word {
                assert!(
                    (0. ..=140.).contains(&(stop.by - start)),
                    "line {i} by {}",
                    stop.by
                );
                assert!(
                    stop.go >= song[i - 1].1.min(start) - 160.,
                    "line {i} leaves early"
                );
            }
        }
    }

    // Sent back on the way: the page keeps its speed and never jumps.
    let mut trips = Trips::default();
    trips.go(0., 440., 0., 100.);
    let mut was = [0.; 2];
    for ms in 0..1200 {
        let now = f64::from(ms);
        if ms == 180 {
            trips.go(now, 440., 0., -40.);
        }
        let y = trips.place(now).unwrap();
        let bent = (y - 2. * was[1] + was[0]).abs();
        assert!(ms < 2 || bent < 0.02, "a kink of {bent} at {ms} ms");
        was = [was[1], y];
    }
    assert_eq!(was[1], -40.);
}

#[test]
fn a_change_of_place_turns_halfway_without_a_jump() {
    for turn_at in [None, Some(3), Some(6), Some(9), Some(14)] {
        for frame in [1. / 60., 1. / 144.] {
            let mut drive = Motion::default();
            let mut shares = [Share::FULL, Share::default()];
            let mut current = 1;
            let mut was = [1., 0.];
            let mut turn: Option<Turn> = None;
            for n in 0..240_u32 {
                let tick = Tick {
                    now: f64::from(n) * frame,
                    frame: u64::from(n) + 1,
                };
                let turned = turn_at == Some(n);
                if turned {
                    current = 0;
                }
                drive.step(current == 1, tick);
                if n == 0 || turned {
                    let all = shares.iter_mut().enumerate();
                    turn = Some(Turn::new(drive, all.map(|(i, s)| (i == current, s))));
                }
                let turn = turn.as_ref().unwrap();
                for (i, share) in shares.iter_mut().enumerate() {
                    turn.draw(drive, i == current, share);
                    let step = (share.now - was[i]).abs();
                    assert!(step < 0.2, "{step} at frame {n}, turned at {turn_at:?}");
                    was[i] = share.now;
                }
            }
            assert_eq!([was[current], was[1 - current]], [1., 0.]);
        }
    }
}

fn open(name: &str) -> Runtime<Preview> {
    let mut rt = runtime(state(name, true, [1100., 760.]).unwrap());
    rt.frame(0.);
    rt.frame(0.);
    rt
}

fn run(rt: &mut Runtime<Preview>, seconds: f64) {
    for _ in 0..(seconds * 60.).round() as usize {
        rt.frame(1. / 60.);
    }
}

fn top(rt: &Runtime<Preview>, line: usize) -> f32 {
    let set = rt.state.page.layer.as_ref().unwrap().sets.last().unwrap();
    let block = set.layout.find(Kind::Line(line)).unwrap();
    set.layout.blocks[block].y - set.y as f32
}

#[test]
fn nothing_wakes_at_rest_and_a_sung_word_builds_no_view() {
    let _scope = HeadlessScopeGuard::enter();
    for name in [
        "blue-beside-38000-paused",
        "blue-beside-38000-plain",
        "missing-beside-0",
    ] {
        let mut rt = open(name);
        run(&mut rt, 1.);
        assert_eq!(rt.wake_deadline(), None, "{name}");
    }

    // In the middle of a line: frames, but no new view.
    let mut rt = open("blue-beside-35000");
    run(&mut rt, 0.5);
    let commits = rt.stats.commits;
    run(&mut rt, 1.);
    assert_eq!(rt.stats.commits, commits);
    assert!(rt.wake_deadline().is_some());
    // Covered in the middle of it, and seen again five seconds on.
    rt.state.seen = false;
    rt.update(|_, _| {});
    rt.frame(0.);
    assert_eq!(rt.wake_deadline(), None, "covered");
    rt.state.position += 5000.;
    rt.state.seen = true;
    rt.update(|_, _| {});
    rt.frame(0.);
    let height = rt.state.place().h;
    assert!((top(&rt, 3) - height * place::HOLD).abs() < 1.);

    // Between two lines one timer waits, for the page to set off.
    let mut rt = open("blue-beside-40500");
    run(&mut rt, 1.);
    let polls = rt.state.polls;
    let clock = 41_500.;
    let due = rt.wake_deadline().expect("the next line");
    assert!(
        (due - (42_770. - 440. - clock) / 1000. - 1.).abs() < 0.03,
        "{due}"
    );
    rt.frame(0.1);
    assert!(rt.state.polls <= polls + 1);
}

#[test]
fn a_reader_goes_ahead_and_comes_back_with_a_line() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = open("blue-beside-36000");
    run(&mut rt, 0.2);
    let id = rt
        .state
        .page
        .layer
        .as_ref()
        .unwrap()
        .sets
        .last()
        .unwrap()
        .id;
    let line = |i: usize| key(id, Kind::Line(i));
    // The arrows let the page go and take the focus along.
    rt.update(move |_, tx| tx.focus_when_shown(key(id, Kind::Line(3)), true));
    rt.frame(0.);
    for _ in 0..5 {
        rt.key(KeyEvent::from(Key::Down));
        rt.frame(1. / 60.);
    }
    assert!(!rt.state.page.follows());
    assert!(rt.find(&line(8)).is_some() && rt.find("lyrics-page-back").is_some());
    let away = top(&rt, 3);
    run(&mut rt, 7.5);
    assert_eq!(
        top(&rt, 3),
        away,
        "the page follows while the reader is ahead"
    );
    // A press on a line goes there in the song, and the page with it.
    rt.click(&line(8));
    run(&mut rt, 1.);
    assert!(rt.state.page.follows());
    assert!(rt.state.now(rt.clock()) >= 82_770.);
    let height = rt.state.place().h;
    assert!((top(&rt, 8) - height * place::HOLD).abs() < 1.);
    assert!(rt.find("lyrics-page-back").is_none());

    // Another song takes over at its own place, with nothing left of the first.
    rt.state.page.show(body("harbour", false));
    rt.update(|_, _| {});
    run(&mut rt, 0.5);
    assert!(rt.find(&line(8)).is_none() && rt.state.page.leaving.is_none());
}

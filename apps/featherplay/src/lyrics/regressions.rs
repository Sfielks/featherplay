use super::*;
use rune::{Env, Key, KeyEvent, Mods, Runtime, tooling::HeadlessScopeGuard};

/// Give every word of the shown lines a time of its own.
pub(crate) fn time_words(s: &mut State) {
    let mut sheet = Sheet::default();
    sheet.lines = s.lyrics.lines().to_vec();
    for (i, line) in sheet.lines.iter().enumerate() {
        let next = sheet.lines.get(i + 1).map(|l| l.start);
        let texts: Vec<_> = line.text.split_whitespace().collect();
        let long = next.map_or(Duration::from_secs(3), |next| next - line.start);
        let start = |n: usize| line.start + long * n as u32 / texts.len() as u32;
        let part = |(n, text): (usize, &&str)| featherplay_lyrics::Part {
            start: start(n),
            end: start(n + 1),
            text: text.to_string(),
            spaced: n > 0,
        };
        sheet
            .words
            .push(texts.iter().enumerate().map(part).collect());
    }
    install(s, sheet.into(), true);
}

/// The key of the first line that is built on the song's page.
pub(crate) fn line_key(rt: &Runtime<State>) -> Option<String> {
    let mut keys = rt.elements().into_iter().filter_map(|e| e.key);
    keys.find(|key| key.starts_with("lyrics-page-") && key.contains("-line-"))
}

/// The line that is sung, and how many of its words have begun.
pub(crate) fn sung(s: &State) -> (Option<usize>, usize) {
    let active = s.lyrics.active(s.position_ms);
    (active, s.lyrics.sung(active, s.position_ms))
}

fn timed_sheet(parts: &[(&str, u64, u64)]) -> Arc<Sheet> {
    let mut sheet = Sheet::default();
    sheet.lines.push(Line {
        start: Duration::ZERO,
        text: parts.iter().map(|p| p.0).collect::<Vec<_>>().join(" "),
    });
    sheet.words.push(
        parts
            .iter()
            .enumerate()
            .map(|(i, &(text, a, b))| featherplay_lyrics::Part {
                start: Duration::from_millis(a),
                end: Duration::from_millis(b),
                text: text.into(),
                spaced: i > 0,
            })
            .collect(),
    );
    Arc::new(sheet)
}

fn syllable_runtime(mini: bool) -> Runtime<State> {
    let mut s = crate::probe::start("still-now-playing", true).unwrap();
    s.settings.reduce_motion = featherplay_store::ReduceMotion::Off;
    s.settings.lyrics_effects = false;
    s.settings.mini_lyrics = mini;
    if mini {
        crate::mini::toggle(&mut s);
    }
    s.lyrics.show(timed_sheet(&[("MMMMMMMM", 0, 2000)]), true);
    s.theme.accent = rune::Color::srgb(0xff0000);
    s.position_ms = 400;
    let size = (720., 540.);
    let mut spec = rune::AppSpec::without_init("lyrics", size, |s: &State, cx| {
        if s.settings.mini_lyrics {
            crate::mini::view(s, 368.)
        } else {
            rune::col().w_full().h_full().child(side(s, cx, 720.))
        }
    });
    spec.poll = Some(|s, _, tx| {
        sweep::move_words(s, true, tx);
        false
    });
    let mut rt = rune::App::new(spec)
        .with_state(s)
        .headless_runtime(size, Env::new(true, 1.));
    rt.frame(0.);
    rt.settle_all();
    rt.frame(0.);
    rt
}

fn red_pixels(rt: &mut Runtime<State>, ms: u64) -> usize {
    let row = if rt.state.settings.mini_lyrics {
        "mini-line-0"
    } else {
        "lyric-0"
    };
    rt.update(|s, _| s.position_ms = ms);
    rt.frame(0.);
    rt.capture_subtree_pixels(row)
        .unwrap()
        .rgba()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 200 && p[1] < 60 && p[2] < 60 && p[3] > 128)
        .count()
}

fn check_syllable_sweep(mini: bool) {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = syllable_runtime(mini);
    let mut red = |ms| red_pixels(&mut rt, ms);
    assert_eq!(red(0), 0);
    let early = red(400);
    let late = red(1600);
    let end = red(2000);
    assert!(
        early > 0 && early < late && late < end,
        "{early} {late} {end}"
    );
    assert_eq!(red(2300), end);
    assert_eq!(red(400), early);
}

#[test]
fn a_syllable_sweeps_in_the_lyrics_and_in_the_mini_player() {
    check_syllable_sweep(false);
    check_syllable_sweep(true);
}

#[test]
fn syllable_sweep_replaces_the_clip_and_handles_overlaps_gaps_and_instant_words() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = syllable_runtime(false);
    rt.update(|s, _| {
        s.lyrics.show(
            timed_sheet(&[("MMMM", 600, 1800), ("MMMM", 200, 1100), ("é", 1900, 1900)]),
            true,
        );
    });
    rt.frame(0.);
    rt.frame(0.);
    assert_eq!(red_pixels(&mut rt, 200), 0);
    assert_eq!(
        rt.state.lyrics.sweep.sample(Duration::ZERO),
        Some(Duration::from_millis(200))
    );
    let second = red_pixels(&mut rt, 500);
    let both = red_pixels(&mut rt, 850);
    let first = red_pixels(&mut rt, 1150);
    let gap = red_pixels(&mut rt, 1800);
    assert!(0 < second && second < both && both < first && first < gap);
    assert_eq!(red_pixels(&mut rt, 1899), gap);
    assert!(red_pixels(&mut rt, 1900) > gap);
}

#[test]
fn syllable_sweep_only_requests_frames_while_visible_and_playing() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = syllable_runtime(false);
    let sample = |rt: &mut Runtime<State>, ms, playing, hidden| {
        rt.state.position_ms = ms;
        rt.state.hidden = hidden;
        let player = rt.state.player.as_mut().unwrap();
        player.audible = true;
        player.playing = playing;
        rt.frame(0.01);
        rt.wake_deadline().is_some()
    };
    let commits = rt.stats.commits;
    assert_eq!(
        rt.state.lyrics.sweep.sample(Duration::from_millis(400)),
        Some(Duration::ZERO)
    );
    assert!(sample(&mut rt, 600, true, false));
    assert!(sample(&mut rt, 800, true, false));
    assert!(!sample(&mut rt, 800, false, false));
    assert!(!sample(&mut rt, 1000, true, true));
    assert!(sample(&mut rt, 1200, true, false));
    assert!(!sample(&mut rt, 2000, true, false));
    assert_eq!(rt.stats.commits, commits);
    rt.set_system_reduced_motion(true);
    rt.frame(0.);
    assert!(!sample(&mut rt, 900, true, false));
}

fn press(rt: &mut Runtime<State>, key: impl Into<KeyEvent>) {
    let event = key.into();
    rt.key(event.clone());
    rt.key_up(event);
    rt.frame(0.01);
}

#[track_caller]
/// Let the stage travel to its end. Its first frame counts as a short one.
fn arrive(rt: &mut Runtime<State>) {
    rt.frame(0.02);
    rt.frame(0.5);
}

fn wait_lines(rt: &mut Runtime<State>) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while rt.state.lyrics.lines().is_empty() {
        assert!(std::time::Instant::now() < deadline, "no lines came");
        std::thread::park_timeout(Duration::from_millis(5));
        rt.frame(0.01);
    }
}

fn wait_for(rt: &mut Runtime<State>, key: &str) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while rt.find(key).is_none() {
        assert!(
            !rt.state.quit && std::time::Instant::now() < deadline,
            "missing {key}"
        );
        std::thread::park_timeout(Duration::from_millis(5));
        rt.frame(0.01);
    }
}

#[test]
fn chooser_marks_the_picked_version_and_offers_both_ways_back_after_none() {
    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("still-lyrics", true).unwrap();
    s.settings.lyrics_lrclib = true;
    sync(&mut s);
    let mut rt = crate::shell::app(s).headless_runtime((1280., 800.), Env::new(true, 1.));
    rt.frame(0.);
    wait_lines(&mut rt);
    let original = rt.state.lyrics.lines().to_vec();
    rt.click("lyrics-menu");
    rt.click("lyrics-choose");
    wait_for(&mut rt, "lyrics-match-3");
    assert_eq!(rt.presented_focus_key(), Some("lyrics-query"));
    assert!(rt.find("lyrics-auto").is_none());
    assert_eq!(
        rt.state.lyrics.sheet.as_ref().unwrap().record,
        Some(lookup::DEMO_RECORD)
    );
    rt.click("lyrics-match-1");
    wait_lines(&mut rt);
    assert_ne!(rt.state.lyrics.lines()[0].text, original[0].text);
    assert_eq!(rt.state.lyrics.sheet.as_ref().unwrap().record, Some(2));
    assert!(matches!(
        rt.state.lyrics.choice().pick,
        Some(LyricsPick::Lrclib { id: 2, .. })
    ));
    rt.click("lyrics-menu");
    rt.click("lyrics-choose");
    assert!(rt.find("lyrics-none").is_none());
    rt.click("lyrics-auto");
    wait_lines(&mut rt);
    assert_eq!(rt.state.lyrics.lines(), original);
    rt.click("lyrics-menu");
    rt.click("lyrics-choose");
    rt.click("lyrics-none");
    wait_for(&mut rt, "now-none");
    assert_eq!(rt.state.lyrics.choice().pick, Some(LyricsPick::None));
    assert!(rt.state.lyrics.lines().is_empty());
    rt.click("now-choose");
    press(&mut rt, Key::Escape);
    assert_eq!(rt.presented_focus_key(), Some("lyrics-menu"));
    assert!(rt.find("lyrics-chooser").is_none());
    rt.click("now-choose");
    rt.click("lyrics-auto");
    wait_lines(&mut rt);
    assert_eq!(rt.state.lyrics.lines(), original);
    assert_eq!(rt.state.lyrics.choice().pick, None);
}

#[test]
fn a_miss_allows_manual_search_in_the_side_tab_and_only_a_choice_offers_recovery() {
    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("still-now-playing", true).unwrap();
    s.settings.lyrics_lrclib = true;
    s.settings.lyrics_word_timed = true;
    let mut rt = crate::shell::app(s).headless_runtime((1280., 800.), Env::new(true, 1.));
    rt.frame(0.);
    rt.click("queue-tab-lyrics");
    wait_for(&mut rt, "lyric-0");
    rt.frame(0.6);
    // The lines stay in place when the last word provider returns empty.
    rt.update(|s, _| {
        s.lyrics.loading = Some(Job(s.transport.runtime.spawn(std::future::pending())));
    });
    rt.frame(0.);
    assert!(rt.find("lyrics-status-slot").is_some());
    assert!(rt.find("lyrics-status").is_none());
    let before = rt.find("lyric-0").unwrap().1;
    rt.update(|s, _| s.lyrics.loading = None);
    rt.frame(0.);
    assert!(rt.find("lyrics-status").is_some());
    assert!((rt.find("lyric-0").unwrap().1 - before).abs() < 0.1);
    rt.update(|s, _| install(s, Arc::new(Sheet::default()), true));
    rt.frame(0.);
    assert!(rt.find("lyrics-auto").is_none());
    assert!(rt.find("lyrics-retry").is_none());
    rt.click_by_role_in("lyrics-side", "button", "Search LRCLIB yourself");
    wait_for(&mut rt, "lyrics-match-0");
    rt.click("lyrics-none");
    wait_for(&mut rt, "lyrics-auto");
    assert_eq!(rt.state.page, Page::NowPlaying);
    assert!(rt.find("lyrics-choose").is_some());
    rt.click_by_role_in("lyrics-side", "button", "Use the automatic match");
    wait_for(&mut rt, "lyric-0");
    assert_eq!(rt.state.lyrics.choice().pick, None);
}

#[test]
fn size_shortcuts_step_only_visible_lyrics_and_leave_window_zoom_alone() {
    use featherplay_store::LyricsSize::{Large, Medium, Small};
    let _scope = HeadlessScopeGuard::enter();
    let s = crate::probe::start("still-lyrics", true).unwrap();
    let zoom = s.settings.zoom;
    let mut rt = crate::shell::app(s).headless_runtime((1280., 800.), Env::new(true, 1.));
    rt.frame(0.);
    let command = |c| KeyEvent {
        key: Key::Command(c),
        mods: Mods::CMD,
    };
    rt.click("lyrics-menu");
    press(&mut rt, command('-'));
    assert_eq!(rt.state.settings.lyrics_size, Medium);
    press(&mut rt, Key::Escape);
    for (key, size) in [
        ('-', Small),
        ('-', Small),
        ('=', Medium),
        ('+', Large),
        ('=', Large),
    ] {
        press(&mut rt, command(key));
        assert_eq!(rt.state.settings.lyrics_size, size);
        assert_eq!(rt.state.settings.zoom, zoom);
    }
}

#[test]
fn disabling_lyrics_closes_the_view_and_blocks_buttons_and_shortcuts() {
    let _scope = HeadlessScopeGuard::enter();
    let s = crate::probe::start("still-now-playing", true).unwrap();
    let mut rt = crate::shell::app(s).headless_runtime((1280., 800.), Env::new(true, 1.));
    rt.frame(0.);
    assert!(rt.find("queue-tab-lyrics").is_some());
    assert!(rt.find("bar-lyrics").is_some());
    rt.click("bar-lyrics");
    assert_eq!(rt.state.page, Page::Lyrics);
    assert!(rt.state.lyrics.request.is_some());
    rt.update(|s, _| change(s, Change::Lyrics(false)));
    rt.frame(0.);
    rt.frame(0.5);
    assert_eq!(rt.state.page, Page::NowPlaying);
    assert!(rt.find("queue-tab-up-next").is_some());
    // The menu stays for what the page can do with the song.
    rt.click("lyrics-menu");
    rt.frame(0.5);
    assert!(rt.find("now-menu").is_some());
    for key in [
        "queue-tab-lyrics",
        "lyrics-immersive",
        "lyrics-translation-toggle",
        "lyrics-look-both",
        "lyrics-choose",
        "lyrics-copy",
    ] {
        assert!(rt.find(key).is_none(), "{key} is still available");
    }
    rt.click("lyrics-menu");
    rt.frame(0.5);
    // It keeps its place in the bar, and says why it does nothing.
    rt.click("bar-lyrics");
    assert_eq!(rt.state.page, Page::NowPlaying);
    let shortcut = rune::KeyEvent {
        key: Key::Command('l'),
        mods: rune::Mods::CMD,
    };
    rt.key(shortcut.clone());
    rt.key_up(shortcut);
    rt.frame(0.01);
    assert_eq!(rt.state.page, Page::NowPlaying);
    assert!(rt.state.lyrics.request.is_none());
}

#[test]
fn a_failed_lookup_retries_on_reopen_but_an_explicit_none_waits_for_automatic() {
    fn loaded(s: &mut State) {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !ready(s) {
            assert!(
                std::time::Instant::now() < deadline,
                "fixture lookup stalled"
            );
            s.drain();
            std::thread::park_timeout(Duration::from_millis(2));
        }
    }

    let mut s = crate::probe::start("lyrics", true).unwrap();
    let original = s.lyrics.lines().to_vec();
    assert!(!original.is_empty());
    s.lyrics.cache.clear();
    install(&mut s, Arc::new(Sheet::failed()), true);
    assert_eq!(view::status_text(&s), "Couldn't load lyrics");
    sync(&mut s);
    assert!(ready(&s));
    s.navigate(Page::Home);
    s.back();
    loaded(&mut s);
    assert_eq!(s.lyrics.lines(), original);

    s.lyrics.nudge(-1);
    pick(&mut s, Some(LyricsPick::None));
    loaded(&mut s);
    s.navigate(Page::Home);
    s.back();
    assert!(ready(&s));
    assert!(s.lyrics.lines().is_empty());
    assert_eq!(view::status_text(&s), "No lyrics for this song");
    assert_eq!(s.lyrics.choice().pick, Some(LyricsPick::None));
    pick(&mut s, None);
    loaded(&mut s);
    assert_eq!(s.lyrics.lines(), original);
    assert_eq!(s.lyrics.timing, Timing::shifted(-500));
}

#[test]
fn cached_plain_lyrics_end_karaoke_without_leaving_immersive_or_restarting_it() {
    let mut s = crate::probe::start("lyrics", true).unwrap();
    s.lyrics.immersive = true;
    s.lyrics.karaoke = true;
    assert!(!s.lyrics.lines().is_empty());

    // Both results are already cached. No provider callback runs on either switch.
    let mut other = s.lyrics.request.clone().unwrap();
    other.words = !other.words;
    let mut plain = Sheet::default();
    plain.plain.push("Untimed".into());
    s.lyrics.cache.push_back((other.clone(), Arc::new(plain)));
    s.settings.lyrics_word_timed = other.words;
    sync(&mut s);
    assert!(ready(&s) && s.lyrics.lines().is_empty());
    assert!(immersive(&s));
    assert!(!s.lyrics.karaoke);
    s.settings.lyrics_word_timed = !other.words;
    sync(&mut s);
    assert!(ready(&s) && !s.lyrics.lines().is_empty());
    assert!(immersive(&s));
    assert!(!s.lyrics.karaoke);
}

#[test]
fn taps_fit_without_seeking_and_navigation_keeps_the_fit_for_line_clicks() {
    let mut s = crate::probe::start("lyrics", true).unwrap();
    motion::long_sheet(&mut s);
    s.lyrics.cache.clear();
    let sheet = s.lyrics.sheet.clone().unwrap();
    install(&mut s, sheet, true);
    s.lyrics.taps = Some(Vec::new());
    for (line, heard) in [(0, 2100), (30, 35100)] {
        s.position_ms = heard;
        press_line(&mut s, line);
        assert_eq!(s.position_ms, heard);
        assert_eq!(s.lyrics.active(heard), Some(line));
    }
    let choice = s.lyrics.choice();
    assert!(choice.tapped);
    assert_eq!(choice.nudge_ms, 1000);
    assert!((choice.speed - 1.1).abs() < 1e-6);
    s.navigate(Page::Home);
    assert!(s.lyrics.taps.is_none());
    s.back();
    assert_eq!(s.page, Page::Lyrics);
    assert_eq!(s.lyrics.choice(), choice);
    press_line(&mut s, 2);
    assert_eq!(s.position_ms, 4330);
}

#[test]
fn a_late_replacement_waits_for_done_and_only_matching_anchors_keep_the_fit() {
    let mut s = crate::probe::start("lyrics", true).unwrap();
    for same_words in [true, false] {
        motion::long_sheet(&mut s);
        s.lyrics.taps = Some(Vec::new());
        s.position_ms = 2500;
        press_line(&mut s, 1);
        let mut replacement = Sheet::default();
        let mut anchor = s.lyrics.lines()[1].clone();
        if !same_words {
            anchor.text = "Different words".into();
        }
        replacement.lines.push(anchor);
        install(&mut s, Arc::new(replacement), true);
        assert_eq!(s.lyrics.lines().len(), 40);
        assert_eq!(s.lyrics.choice().nudge_ms, 500);
        finish_taps(&mut s);
        assert_eq!(s.lyrics.lines().len(), 1);
        assert_eq!(s.lyrics.choice().tapped, same_words);
        assert_eq!(s.lyrics.choice().nudge_ms, if same_words { 500 } else { 0 });
    }
}

#[test]
fn enter_taps_the_next_sung_line_and_escape_finishes_before_leaving_lyrics() {
    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("still-lyrics", true).unwrap();
    // Installing synthetic lines without a current request would exercise the
    // clock but silently skip the per-song save.
    let id = s.current().expect("frozen fixture track").id.clone();
    assert_eq!(s.lyrics.request.as_ref().unwrap().id, id);
    assert!(!s.lyrics.lines().is_empty());
    s.position_ms = 3200;
    let mut sheet = Sheet::default();
    for (sec, value) in [(1, "First"), (4, "  "), (5, "Second")] {
        sheet.lines.push(Line {
            start: Duration::from_secs(sec),
            text: value.into(),
        });
    }
    install(&mut s, Arc::new(sheet), true);
    let mut rt = crate::shell::app(s).headless_runtime((1280., 800.), Env::new(true, 1.));
    rt.frame(0.);
    rt.click("lyrics-menu");
    rt.click("lyrics-timing-open");
    rt.click("lyrics-tap");
    assert!(rt.find("lyrics-tap-done").is_some());
    let heard = rt.state.position_ms;
    assert_eq!(heard, 3200);
    assert_eq!(rt.state.lyrics.active(heard), Some(0));
    press(&mut rt, Key::Enter);
    let taps = rt.state.lyrics.taps.as_ref().unwrap();
    assert_eq!(taps.len(), 1);
    assert_eq!(taps[0].lyric, Duration::from_secs(5));
    assert_eq!(taps[0].song, Duration::from_millis(heard));
    assert_eq!(rt.state.lyrics.timing, Timing::shifted(-1800));
    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.page, Page::Lyrics);
    assert_eq!(rt.state.current().unwrap().id, id);
    assert!(rt.state.lyrics.taps.is_none());
    assert_eq!(rt.state.position_ms, heard);
    assert_eq!(rt.state.lyrics.active(heard), Some(2));
    assert_eq!(rt.state.lyrics.choice().nudge_ms, heard as i32 - 5000);
    assert!(rt.state.lyrics.choice().tapped);
    rt.click("lyrics-menu");
    rt.click("lyrics-timing-open");
    rt.click("lyrics-reset");
    assert_eq!(rt.state.lyrics.choice(), LyricsChoice::default());
    rt.click("lyrics-tap");
    rt.click("lyrics-immersive");
    assert!(immersive(&rt.state) && rt.state.lyrics.taps.is_some());
    rt.click("lyrics-tap-done");
    assert!(immersive(&rt.state) && rt.state.lyrics.taps.is_none());
}

#[test]
fn a_miss_gives_the_page_to_the_cover_and_a_press_looks_again() {
    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("still-lyrics", true).unwrap();
    s.settings.reduce_motion = featherplay_store::ReduceMotion::Off;
    s.settings.nowplaying_side_open = false;
    let mut rt = crate::shell::app(s).headless_runtime((1100., 760.), Env::new(true, 1.));
    rt.frame(0.);
    wait_lines(&mut rt);
    arrive(&mut rt);
    let cover = |rt: &Runtime<State>| rt.presented("now-cover").unwrap().0;
    let small = cover(&rt);

    rt.update(|s, _| install(s, Arc::new(Sheet::default()), true));
    rt.frame(0.);
    rt.frame(0.05);
    let half = cover(&rt);
    arrive(&mut rt);
    let large = cover(&rt);
    assert!(
        small[2] < half[2] && half[2] < large[2],
        "{small:?} {half:?} {large:?}"
    );
    assert!(rt.find("now-none").is_some() && rt.find("now-line").is_none());

    rt.update(|s, _| install(s, Arc::new(Sheet::failed()), true));
    rt.frame(0.);
    rt.click("bar-lyrics");
    wait_lines(&mut rt);
    arrive(&mut rt);
    assert_eq!(cover(&rt), small);

    rt.click("bar-cover");
    arrive(&mut rt);
    assert_eq!(rt.state.page, Page::Home);
    // The microphone opens the lines, and leaves you where you were.
    for page in [Page::Lyrics, Page::Home] {
        rt.click("bar-lyrics");
        arrive(&mut rt);
        assert_eq!(rt.state.page, page);
    }
    rt.click("bar-cover");
    arrive(&mut rt);
    assert!(showing(&rt.state), "returning forgot the session choice");
    let shortcut = KeyEvent {
        key: Key::Command('l'),
        mods: Mods::CMD,
    };
    press(&mut rt, shortcut.clone());
    arrive(&mut rt);
    assert_eq!(rt.state.page, Page::NowPlaying);
    assert_eq!(cover(&rt), large);
    let left = rt.elements();
    let left = left.iter().filter_map(|e| e.key.as_deref());
    let left: Vec<_> = left.filter(|k| k.starts_with("lyrics-page")).collect();
    assert!(left.is_empty(), "words over the cover: {left:?}");
    // The line that is sung brings the words back.
    rt.click("now-line");
    arrive(&mut rt);
    assert_eq!(rt.state.page, Page::Lyrics);

    // Up next takes their place in this window. The button and its key put it
    // away again, also from the library, and half-way.
    let words = |rt: &Runtime<State>| {
        let all = rt.elements();
        let mut keys = all.iter().filter_map(|e| e.key.as_deref());
        keys.any(|k| k.starts_with("lyrics-page-") && k.contains("-line-"))
    };
    assert!(words(&rt));
    rt.click("queue");
    arrive(&mut rt);
    assert!(!words(&rt) && rt.find("queue-card").is_some());
    rt.click("bar-lyrics");
    arrive(&mut rt);
    assert!(words(&rt) && rt.find("queue-card").is_none());
    rt.click("queue");
    rt.frame(0.02);
    rt.frame(0.05);
    press(&mut rt, shortcut.clone());
    arrive(&mut rt);
    assert!(words(&rt) && rt.find("queue-card").is_none());
    rt.click("queue");
    arrive(&mut rt);
    rt.click("song-back");
    arrive(&mut rt);
    rt.click("bar-lyrics");
    rt.frame(0.02);
    assert_eq!(
        rt.state.scene.card().value(),
        0.,
        "Up next flew over the page"
    );
    arrive(&mut rt);
    assert!(words(&rt) && rt.state.page == Page::Lyrics);
}

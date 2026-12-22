//! Keep the clicked chapter marked even when the end of the page prevents
//! its heading from reaching the reading line. Manual input takes over.
use rune::{ScrollPos, ScrollSource, Tx};

use super::{State, Tab};
use crate::ui::motion::DRAWER;

pub(super) const LIST: &str = "preferences-scroll";
pub(super) const FILTERED: &str = "preferences-scroll-search";

pub(super) struct Glide {
    list: &'static str,
    start: f64,
    duration: f64,
    from: f32,
    to: f32,
}

pub(super) fn go(s: &mut State, tx: &mut Tx, list: &'static str, tab: Tab, y: f32) {
    s.wheel.stop();
    tx.stop_scroll(list);
    let p = &mut s.preferences;
    p.tab = tab;
    p.index_locked = true;
    let from = p.position.offset[1];
    let to = (y - 14.).clamp(0., p.position.max[1]);
    let distance = (to - from).abs();
    if s.wheel.reduced.get() || distance < 1. {
        p.glide = None;
        tx.scroll_to_y(list, to);
    } else {
        p.glide = Some(Glide {
            list,
            start: tx.clock(),
            duration: (210. + f64::from(distance / 12.).round()).clamp(220., 360.) / 1000.,
            from,
            to,
        });
        tx.request_poll();
    }
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) {
    let p = &mut s.preferences;
    let Some(g) = &p.glide else { return };
    if s.hidden || !p.index_locked {
        interrupt(s);
        return;
    }
    let elapsed = tx.clock() - g.start;
    if elapsed >= g.duration || s.wheel.reduced.get() {
        tx.scroll_to_y(g.list, g.to);
        p.glide = None;
    } else {
        let progress = DRAWER.eval((elapsed / g.duration) as f32);
        tx.scroll_to_y(g.list, g.from + (g.to - g.from) * progress);
        tx.wake_after(std::time::Duration::ZERO);
    }
}

// Chapter buttons and the settings content have separate scroll views.
// Route paging from the index to the page the user is reading.
pub(crate) fn page_key(s: &mut State, e: &rune::KeyEvent, tx: &mut Tx) -> bool {
    if !e.mods.is_empty() || tx.text_focused() {
        return false;
    }
    let list = if super::Query::new(&s.preferences.search.text, 2).is_empty() {
        LIST
    } else {
        FILTERED
    };
    match e.key {
        rune::Key::Home => tx.scroll_to_instant(list, 0., 0.),
        rune::Key::End => tx.scroll_to_bottom_instant(list),
        rune::Key::PageUp => tx.scroll_page(list, -1),
        rune::Key::PageDown => tx.scroll_page(list, 1),
        _ => return false,
    }
    s.wheel.stop();
    interrupt(s);
    true
}

pub(crate) fn interrupt(s: &mut State) {
    s.preferences.glide = None;
    s.preferences.index_locked = false;
}

// Smoothed wheel ticks arrive at the offset observer as programmatic scrolls.
// Cancel before the next poll can write another sample over the user's input.
pub(crate) fn wheel(s: &mut State, key: &str) {
    if matches!(key, LIST | FILTERED) {
        interrupt(s);
    }
}

pub(super) fn scrolled(s: &mut State, tx: &mut Tx, pos: ScrollPos, sections: &[(Tab, f32)]) {
    if matches!(pos.source, ScrollSource::Direct | ScrollSource::Momentum) {
        interrupt(s);
    }
    let p = &mut s.preferences;
    p.position = pos;
    if !p.index_locked {
        let offset = pos.offset[1];
        let at_end = pos.max[1] > 0. && offset >= pos.max[1] - 1.;
        let line = offset + (pos.viewport[1] * 0.25).clamp(48., 160.);
        if let Some(&(tab, _)) = sections
            .iter()
            .rfind(|&&(_, top)| at_end || line >= top)
            .or_else(|| sections.first())
            && p.tab != tab
        {
            p.tab = tab;
            return;
        }
    }
    tx.live_only();
}

#[cfg(all(test, feature = "probe"))]
mod tests {
    use super::*;
    use featherplay_store::ReduceMotion;
    use rune::{Env, Key, KeyEvent, Mods, Runtime, WheelEvent, tooling::HeadlessScopeGuard};

    fn settings(motion: ReduceMotion) -> Runtime<State> {
        let mut s = crate::probe::start("settings", true).unwrap();
        s.settings.reduce_motion = motion;
        // Isolate scrolling from first-visit device and integration updates.
        s.preferences.seen.fill(true);
        let mut rt = crate::shell::app(s).headless_runtime((1920., 1080.), Env::new(true, 1.));
        rt.check_live_only(false);
        rt.frame(0.);
        rt.frame(0.5);
        // Let the page rise into place and its covers arrive.
        rt.frame(0.5);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !crate::art::perf_ready(&rt.state) {
            assert!(std::time::Instant::now() < deadline, "missing covers");
            std::thread::park_timeout(std::time::Duration::from_millis(2));
            rt.frame(0.);
        }
        rt
    }

    fn offset(rt: &Runtime<State>) -> f64 {
        rt.scroll_offset_f64(LIST).unwrap().1
    }

    fn selected(rt: &Runtime<State>, tab: Tab) -> bool {
        let key = format!("preferences-tab-{}", tab as usize);
        rt.accessibility_tree().nodes.iter().any(|(_, node)| {
            node.author_id() == Some(key.as_str()) && node.is_selected() == Some(true)
        })
    }

    fn turn(rt: &mut Runtime<State>, ticks: f32) {
        let (x, y) = rt.find(LIST).unwrap();
        rt.wheel_event(
            WheelEvent::new(0., ticks * 60.)
                .at(x, y)
                .notch(true)
                .ticks(Some(ticks)),
        );
        rt.frame(0.);
        rt.frame(0.48);
        rt.frame(0.);
    }

    fn press(rt: &mut Runtime<State>, key: impl Into<KeyEvent>) {
        let event = key.into();
        rt.key(event.clone());
        rt.key_up(event);
        rt.frame(0.);
    }

    const BACKTAB: KeyEvent = KeyEvent {
        key: Key::Tab,
        mods: Mods::SHIFT,
    };

    #[test]
    fn discord_edits_stay_local_until_applied_and_its_picker_returns_focus() {
        use featherplay_store::DiscordTime;

        let _scope = HeadlessScopeGuard::enter();
        let mut rt = settings(ReduceMotion::On);
        rt.update(|s, _| {
            crate::preferences::preview_discord(s);
            s.settings.discord_options.time = DiscordTime::Bar;
        });
        rt.frame(0.);
        rt.click(&format!("preferences-tab-{}", Tab::Discord as usize));
        rt.frame(0.);
        rt.click("pref-edit-Custom app ID");
        let value = "12345678901234567";
        press(&mut rt, Key::Text(value.into()));
        assert!(rt.state.settings.discord_options.custom_app_id.is_empty());
        rt.click("pref-discord-apply");
        assert_eq!(rt.state.settings.discord_options.custom_app_id, value);
        rt.click("pref-discord-default");
        assert!(rt.state.settings.discord_options.custom_app_id.is_empty());

        rt.click("pref-Time");
        press(&mut rt, Key::Escape);
        assert!(rt.find("preferences-options").is_none());
        assert_eq!(rt.state.settings.discord_options.time, DiscordTime::Bar);
        assert_eq!(rt.presented_focus_key(), Some("pref-Time"));
        rt.click("pref-Time");
        rt.click("pref-Time-1");
        assert_eq!(rt.state.settings.discord_options.time, DiscordTime::Elapsed);
        assert!(rt.find("preferences-options").is_none());
    }

    #[test]
    fn segmented_settings_have_one_tab_stop_and_arrows_save_the_focused_choice() {
        use featherplay_controller::controller::{AccountAction, Action, Change};
        use featherplay_store::SkipSilence::{Everywhere, Off, StartAndEnd};

        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("still-settings", true).unwrap();
        s.settings.skip_silence = StartAndEnd;
        s.settings.reduce_motion = ReduceMotion::On;
        let mut rt = crate::shell::app(s).headless_runtime((1280., 1080.), Env::new(true, 1.));
        rt.frame(0.);
        rt.focus_by_role("switch", &rt.state.tr("Skip explicit songs"));
        let mut actions = rt.state.transport.capture_actions();
        press(&mut rt, Key::Tab);
        assert_eq!(rt.presented_focus_key(), Some("pref-Skip silence-1"));
        for (key, index, value) in [
            (Key::Right, 2, Everywhere),
            (Key::Right, 0, Off),
            (Key::Left, 2, Everywhere),
            (Key::Home, 0, Off),
            (Key::End, 2, Everywhere),
        ] {
            press(&mut rt, key);
            let id = format!("pref-Skip silence-{index}");
            assert_eq!(rt.presented_focus_key(), Some(id.as_str()));
            assert_eq!(rt.state.settings.skip_silence, value);
            let Action::Account(AccountAction::Set(Change::SkipSilence(saved))) =
                actions.try_recv().unwrap()
            else {
                panic!("expected a Skip silence change");
            };
            assert_eq!(saved, value);
        }
        assert!(rt.state.current().is_some());
        press(&mut rt, Key::Text(" ".into()));
        press(&mut rt, Key::Tab);
        assert!(
            rt.presented_focus_key()
                .unwrap()
                .starts_with("pref-Crossfade-")
        );
        press(&mut rt, BACKTAB);
        assert_eq!(rt.presented_focus_key(), Some("pref-Skip silence-2"));
        assert!(actions.is_empty(), "Space or Tab sent an extra action");
    }

    #[test]
    fn tab_takes_over_a_chapter_glide_and_reveals_controls_in_both_directions() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = settings(ReduceMotion::Off);
        rt.focus_by_role_in("preferences-index", "button", &rt.state.tr("About"));
        press(&mut rt, Key::Enter);
        rt.frame(0.08);
        assert!(offset(&rt) > 0. && rt.state.preferences.glide.is_some());
        press(&mut rt, Key::Tab);
        assert!(rt.state.preferences.glide.is_none());
        rt.frame(0.5);
        assert_eq!(rt.presented_focus_key(), Some("pref-Prefer song versions"));

        rt.update(|s, _| s.settings.reduce_motion = ReduceMotion::On);
        rt.set_viewport((1920., 600.), 1.);
        rt.frame(0.);
        let [_, top, _, height] = rt.presented(LIST).unwrap().0;
        let focused = |rt: &Runtime<State>| {
            let key = rt.presented_focus_key().unwrap();
            let [_, y, _, h] = rt.presented(key).unwrap().0;
            assert!(
                h > 0. && y >= top && y + h <= top + height,
                "{key} at {y} + {h}"
            );
            key.to_owned()
        };
        let mut stops = vec![focused(&rt)];
        while stops.last().unwrap() != "pref-link-Music account" {
            assert!(stops.len() < 150, "Tab never reached Account");
            let before = offset(&rt);
            press(&mut rt, Key::Tab);
            assert!(offset(&rt) >= before);
            stops.push(focused(&rt));
        }
        assert!(stops.len() > 20 && offset(&rt) > 2000.);
        for expected in stops.iter().rev().skip(1) {
            let before = offset(&rt);
            press(&mut rt, BACKTAB);
            assert_eq!(&focused(&rt), expected);
            assert!(offset(&rt) <= before);
        }
    }

    #[test]
    fn chapter_glides_without_rebuilding_and_yields_to_the_wheel() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = settings(ReduceMotion::Off);
        rt.click("preferences-tab-5");
        rt.frame(0.);
        let commits = rt.stats.commits;
        let samples = std::array::from_fn::<_, 10, _>(|_| {
            rt.frame(0.04);
            offset(&rt)
        });
        let end = samples[9];
        assert!(
            end > 1000. && samples[0] > 20. && samples[0] < end - 20.,
            "{samples:?}"
        );
        assert!(
            samples.windows(2).all(|pair| pair[0] <= pair[1]),
            "{samples:?}"
        );
        assert_eq!(rt.stats.commits, commits);
        assert!(selected(&rt, Tab::Account));
        rt.click("preferences-tab-0");
        rt.frame(0.09);
        let mid = offset(&rt);
        assert!(mid > 20. && mid < end - 20.);
        turn(&mut rt, -1.);
        assert!((offset(&rt) - mid - 60.).abs() < 0.1);
        rt.click("preferences-tab-9");
        rt.frame(0.64);
        assert!(selected(&rt, Tab::Home));
    }

    #[test]
    fn reduced_motion_lands_at_once_and_wheel_and_keys_restore_the_index() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = settings(ReduceMotion::On);
        rt.click("preferences-tab-5");
        assert!(offset(&rt) > 1000. && selected(&rt, Tab::Account));
        turn(&mut rt, 120.);
        assert_eq!(offset(&rt), 0.);
        assert!(selected(&rt, Tab::Playback));
        rt.update(|s, _| s.settings.reduce_motion = ReduceMotion::Off);
        rt.frame(0.);
        rt.click("preferences-tab-5");
        rt.frame(0.08);
        let (x, y) = rt.find(LIST).unwrap();
        rt.pointer_move(x, y);
        press(&mut rt, Key::Home);
        rt.frame(0.48);
        assert_eq!(offset(&rt), 0.);
        assert!(selected(&rt, Tab::Playback));
    }
}

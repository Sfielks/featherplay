//! Settings as somebody uses them, whatever way leads to the sections.

use rune::{Env, Key, KeyEvent, Mods, Runtime, TextEdit, tooling::HeadlessScopeGuard};

use featherplay_core::model::ArtistRef;
use featherplay_store::{ColourTheme, DiscordTime, Loudness, ReduceMotion};

use super::page::{FILTERED, LIST};
use super::table::{self, LOGIN, SECTIONS};
use super::*;

fn window(set: impl FnOnce(&mut State)) -> Runtime<State> {
    let mut s = crate::probe::start("still-settings", true).unwrap();
    s.settings.reduce_motion = ReduceMotion::On;
    preview_discord(&mut s);
    s.preferences.tab = Tab::Playback;
    set(&mut s);
    let mut rt = crate::shell::app(s).headless_runtime((1280., 800.), Env::new(true, 1.));
    rt.frame(0.);
    rt.frame(0.5);
    rt
}

/// Every setting that others hang under.
fn open_all(s: &mut State) {
    let p = &mut s.settings;
    p.crossfade = 2;
    p.sleep_timer = true;
    p.find_speakers = true;
    p.lyrics = true;
    p.lyrics_translation = true;
    p.desktop_lyrics.on = true;
    p.scrobbling = true;
    p.keep_listening_stats = true;
    p.discord_options.clear_on_pause = true;
    p.colour_theme = ColourTheme::Nord;
    p.shortcuts = true;
    p.hotkeys = Some(editor::default_keys());
    p.quick_search = true;
    p.proxy = "http://localhost:8080".into();
    p.local_api = true;
    p.check_for_updates = true;
}

fn settle(rt: &mut Runtime<State>) {
    for _ in 0..5 {
        rt.frame(1. / 60.);
    }
}

fn press(rt: &mut Runtime<State>, key: impl Into<KeyEvent>) {
    let event = key.into();
    rt.key(event.clone());
    rt.key_up(event);
    settle(rt);
}

fn open(rt: &mut Runtime<State>, tab: Tab) {
    rt.click(&format!("preferences-tab-{}", tab as usize));
    settle(rt);
}

fn look_for(rt: &mut Runtime<State>, text: &str) {
    rt.update(|s, _| {
        s.preferences.search = TextEdit::new(text.to_owned());
        page::searched(s);
    });
    settle(rt);
}

fn row(name: &str) -> String {
    format!("pref-row-{name}")
}

fn offset(rt: &Runtime<State>, list: &str) -> f64 {
    rt.scroll_offset_f64(list).unwrap().1
}

/// Turn a switch over.
fn turn(rt: &mut Runtime<State>, name: &str) {
    let key = format!("pref-{name}");
    let was = rt.state.settings.clone();
    rt.update(|_, tx| tx.scroll_key_to(key.as_str(), 200.));
    rt.frame(1. / 60.);
    rt.click(&key);
    assert_ne!(rt.state.settings, was, "{name}");
}

#[test]
fn every_setting_works_in_its_section_and_where_a_search_finds_it() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(open_all);
    let mut switches = 0;
    for section in &SECTIONS {
        open(&mut rt, section.tab);
        let entries: Vec<_> = section
            .groups
            .iter()
            .flat_map(|(_, rows)| *rows)
            .filter(|e| e.available(&rt.state) && e.name != "Licences")
            .collect();
        let is_switch: Vec<_> = {
            let tree = rt.accessibility_tree();
            let role = |name: &str| {
                let key = format!("pref-{name}");
                tree.nodes.iter().any(|(_, node)| {
                    node.author_id() == Some(key.as_str()) && node.toggled().is_some()
                })
            };
            entries.iter().map(|e| role(e.name)).collect()
        };
        for (e, switch) in entries.into_iter().zip(is_switch) {
            assert!(rt.find(&row(e.name)).is_some(), "{} has no row", e.name);
            // What starts with the desktop is not kept with the settings.
            let switch = switch && e.name != LOGIN;
            let was = rt.state.settings.clone();
            if switch {
                turn(&mut rt, e.name);
                switches += 1;
            }
            // The switches above brought the saved filters, which block nobody.
            if e.name == "Blocked artists" {
                rt.state.filters.artists = vec![ArtistRef {
                    name: "Somebody".into(),
                    id: None,
                }];
            }
            let label = e.label(&rt.state);
            look_for(&mut rt, &label);
            assert!(rt.find(&row(e.name)).is_some(), "{label} is not found");
            if switch {
                turn(&mut rt, e.name);
                if e.name == "High contrast" {
                    // It takes the place of the theme, and leaves the Default one.
                    rt.update(|s, _| s.settings = was);
                } else {
                    assert_eq!(rt.state.settings, was, "{label}");
                }
            }
            // The way to it from anywhere else ends on its control.
            rt.update(|s, _| search(s, label.clone()));
            settle(&mut rt);
            assert_eq!(rt.state.preferences.tab, section.tab, "{label}");
            let at = rt.presented_focus_key().unwrap_or_default().to_owned();
            assert!(at.starts_with("pref-"), "{label} leads to {at:?}");
            let (_, y) = rt.find(&row(e.name)).unwrap();
            assert!((0. ..800.).contains(&y), "{label} is out of view: {y}");
        }
    }
    assert!(switches > 30, "only {switches} switches");
}

#[test]
fn a_setting_under_another_one_shows_with_it_and_says_what_to_turn_on() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(|s| {
        s.settings.crossfade = 0;
        s.settings.hotkeys = None;
        s.settings.local_api = false;
    });
    for (tab, name, first) in [
        (Tab::Playback, "Fade on skip", "Crossfade"),
        (Tab::Window, "Play or pause", "Global hotkeys"),
        (Tab::Network, "Access token", "API server"),
    ] {
        if !table::find(name).unwrap().1.available(&rt.state) {
            continue;
        }
        look_for(&mut rt, "");
        open(&mut rt, tab);
        assert!(rt.find(&row(name)).is_none(), "{name} shows alone");
        let label = rt.state.tr(name);
        look_for(&mut rt, &label);
        assert!(rt.find(&row(name)).is_some());
        assert!(rt.find(&format!("pref-{name}")).is_none());
        rt.click(&format!("pref-show-{name}"));
        settle(&mut rt);
        assert_eq!(rt.state.preferences.landed, Some(first));
        assert_eq!(rt.state.preferences.tab, tab);
    }
    open(&mut rt, Tab::Playback);
    rt.update(|s, _| {
        save(s, Change::Crossfade(5));
    });
    settle(&mut rt);
    assert!(rt.find(&row("Fade on skip")).is_some());
}

#[test]
fn a_section_keeps_its_place_through_others_and_a_search() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(|_| {});
    rt.update(|_, tx| tx.scroll_to_instant(LIST, 0., 240.));
    settle(&mut rt);
    assert_eq!(offset(&rt, LIST), 240.);
    open(&mut rt, Tab::Sound);
    assert_eq!(offset(&rt, LIST), 0., "a section opens at its top");
    open(&mut rt, Tab::Playback);
    assert_eq!(offset(&rt, LIST), 240., "another section");

    rt.click("preferences-search");
    press(&mut rt, Key::Text("play".into()));
    assert_eq!(offset(&rt, FILTERED), 0.);
    rt.update(|_, tx| tx.scroll_to_instant(FILTERED, 0., 150.));
    settle(&mut rt);
    press(&mut rt, Key::Text("b".into()));
    assert_eq!(offset(&rt, FILTERED), 0., "other results");
    press(&mut rt, Key::Escape);
    assert_eq!(offset(&rt, LIST), 240., "a search");
    assert_eq!(rt.presented_focus_key(), Some("preferences-search"));
}

#[test]
fn the_keyboard_goes_through_sections_then_rows_and_answers_choose_with_the_arrows() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(|s| s.settings.loudness = Loudness::Off);
    let first = format!("preferences-tab-{}", Tab::Playback as usize);
    rt.update(|_, tx| tx.focus(first, true));
    settle(&mut rt);
    press(&mut rt, Key::Right);
    assert_eq!(rt.state.preferences.tab, Tab::Sound);
    let chosen = format!("preferences-tab-{}", Tab::Sound as usize);
    assert_eq!(rt.presented_focus_key(), Some(chosen.as_str()));
    // One stop for all sections, one for the three answers.
    for stop in ["pref-Match song volumes", "pref-Even out loudness-0"] {
        press(&mut rt, Key::Tab);
        assert_eq!(rt.presented_focus_key(), Some(stop));
    }
    for (key, at, value) in [
        (Key::Right, 1, Loudness::Light),
        (Key::Right, 2, Loudness::Strong),
        (Key::Right, 0, Loudness::Off),
        (Key::End, 2, Loudness::Strong),
    ] {
        press(&mut rt, key);
        let key = format!("pref-Even out loudness-{at}");
        assert_eq!(rt.presented_focus_key(), Some(key.as_str()));
        assert_eq!(rt.state.settings.loudness, value);
    }
    press(&mut rt, Key::Tab);
    assert_eq!(rt.presented_focus_key(), Some("pref-Equalizer"));
    let back = KeyEvent {
        key: Key::Tab,
        mods: Mods::SHIFT,
    };
    press(&mut rt, back);
    assert_eq!(rt.presented_focus_key(), Some("pref-Even out loudness-2"));
}

#[test]
fn a_typed_value_waits_for_save_and_a_list_gives_the_focus_back() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(|s| s.settings.discord_options.time = DiscordTime::Bar);
    open(&mut rt, Tab::Discord);
    let id = "12345678901234567";
    rt.update(|_, tx| tx.focus("pref-edit-DiscordId", true));
    settle(&mut rt);
    press(&mut rt, Key::Text("12".into()));
    press(&mut rt, Key::Enter);
    assert!(
        rt.state
            .preferences
            .drafts
            .wrong(editor::Field::DiscordId)
            .is_some()
    );
    press(&mut rt, Key::Text(id[2..].into()));
    assert!(rt.state.settings.discord_options.custom_app_id.is_empty());
    rt.click("pref-save-DiscordId");
    settle(&mut rt);
    assert_eq!(rt.state.settings.discord_options.custom_app_id, id);

    let list = form::LIST;
    rt.update(|_, tx| tx.scroll_key_to("pref-Time", 300.));
    settle(&mut rt);
    rt.click("pref-Time");
    settle(&mut rt);
    assert!(rt.find(list).is_some());
    press(&mut rt, Key::Escape);
    assert!(rt.find(list).is_none());
    assert_eq!(rt.presented_focus_key(), Some("pref-Time"));
    assert_eq!(rt.state.settings.discord_options.time, DiscordTime::Bar);
    press(&mut rt, Key::Enter);
    rt.click("pref-Time-1");
    settle(&mut rt);
    assert_eq!(rt.state.settings.discord_options.time, DiscordTime::Elapsed);
}

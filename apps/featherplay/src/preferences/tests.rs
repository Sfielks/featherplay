//! Settings as somebody uses them, whatever way leads to the sections.

use rune::{Env, Key, KeyEvent, Mods, Runtime, TextEdit, tooling::HeadlessScopeGuard};

use featherplay_core::{
    model::{ArtistRef, TrackId},
    tr,
};
use featherplay_store::{
    ColourTheme, DiscordTime, Loudness, LyricsSize, ReduceMotion, Settings, StripPlace, StripSize,
};

use super::page::{FILTERED, LIST};
use super::table::{self, LOGIN, SECTIONS};
use super::*;

mod moves;
mod safety;
mod ways;

fn window(set: impl FnOnce(&mut State)) -> Runtime<State> {
    sized(1280., set)
}

fn sized(width: f32, set: impl FnOnce(&mut State)) -> Runtime<State> {
    let mut s = crate::probe::start("still-settings", true).unwrap();
    s.settings.reduce_motion = ReduceMotion::On;
    preview_discord(&mut s);
    s.preferences.tab = Tab::Playback;
    set(&mut s);
    let mut rt = crate::shell::app(s).headless_runtime((width, 800.), Env::new(true, 1.));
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
    let mut frame = None;
    for section in &SECTIONS {
        open(&mut rt, section.tab);
        let body = format!("preferences-body-{}", section.tab as usize);
        let [x, y, w, _] = rt.presented(&body).unwrap().0;
        let was = *frame.get_or_insert([x, y, w]);
        assert_eq!([x, y, w], was, "{} moves the page", section.name);
        let entries: Vec<_> = section
            .groups
            .iter()
            .flat_map(|group| group.rows)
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
            // A proxy would find the servers itself.
            if e.name == "Look up YouTube directly" {
                rt.update(|s, _| s.settings.proxy.clear());
            }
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
fn a_setting_that_waits_for_another_one_says_so_and_leads_there() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(|s| {
        s.settings.crossfade = 0;
        s.settings.lyrics_translation = false;
        s.settings.local_api = false;
        s.settings.discord = false;
    });
    let waits: Vec<_> = table::all()
        .filter(|(_, e)| e.available(&rt.state))
        .filter_map(|(tab, e)| Some((tab, e, e.blocker(&rt.state)?)))
        .collect();
    assert!(waits.len() > 15, "only {}", waits.len());
    for (tab, e, first) in waits {
        open(&mut rt, tab);
        let needs = tr!("Needs {}", table::find(first).unwrap().1.label(&rt.state));
        // Every one of its controls, also for somebody who hears them.
        let tree = rt.accessibility_tree();
        let own = format!("pref-{}", e.name);
        let mut controls = tree.nodes.iter().filter(|(_, node)| {
            let id = node.author_id().unwrap_or_default();
            id == own || id.strip_prefix(&own).is_some_and(|n| n.starts_with('-'))
        });
        if e.folded(&rt.state) {
            assert!(controls.next().is_none(), "{} is folded away", e.name);
            continue;
        }
        assert!(
            controls.all(|(_, node)| node.is_disabled()
                && node
                    .description()
                    .is_some_and(|said| said.starts_with(&needs))),
            "{} does not say {needs}",
            e.name
        );
        let was = rt.state.settings.clone();
        rt.update(|_, tx| tx.scroll_key_to(row(e.name), 200.));
        settle(&mut rt);
        if rt.find(&own).is_some() {
            rt.click(&own);
        }
        assert_eq!(rt.state.settings, was, "{}", e.name);
        let link = format!("pref-needs-{}", e.name);
        if rt.find(&link).is_some() {
            rt.click(&link);
            settle(&mut rt);
            assert_eq!(rt.state.preferences.landed, Some(first));
        }
    }

    // The language of a translation comes before the lines are sent anywhere.
    open(&mut rt, Tab::Lyrics);
    rt.update(|_, tx| tx.scroll_key_to("pref-Translation language", 300.));
    settle(&mut rt);
    rt.click("pref-Translation language");
    settle(&mut rt);
    rt.click("pref-Translation language-1");
    settle(&mut rt);
    assert_eq!(rt.state.settings.lyrics_translation_target, "en");
    assert!(!rt.state.settings.lyrics_translation);
    rt.state.settings.lyrics = false;
    let (_, language) = table::find("Translation language").unwrap();
    assert_eq!(language.blocker(&rt.state), Some("Show lyrics"));
}

#[test]
fn a_reset_of_the_lyrics_leaves_what_is_on_and_who_is_asked() {
    let _scope = HeadlessScopeGuard::enter();
    let song = TrackId("song".into());
    let mut kept = Settings {
        lyrics: true,
        lyrics_lrclib: !Settings::default().lyrics_lrclib,
        lyrics_word_timed: !Settings::default().lyrics_word_timed,
        lyrics_translation: true,
        lyrics_translation_target: "de".into(),
        lyrics_effects: !Settings::default().lyrics_effects,
        mini_lyrics: !Settings::default().mini_lyrics,
        ..Settings::default()
    };
    kept.desktop_lyrics.on = true;
    kept.desktop_lyrics.hinted = true;
    kept.reduce_motion = ReduceMotion::On;
    let mut rt = window(|s| {
        s.settings = kept.clone();
        s.settings.lyrics_size = LyricsSize::Large;
        let strip = &mut s.settings.desktop_lyrics;
        strip.size = StripSize::Large;
        strip.locked = true;
        strip.place = Some(StripPlace {
            x: 900,
            bottom: 400,
            screen: [0, 0, 1920, 1040],
        });
        crate::lyrics::delay(s, &song, 500);
    });
    open(&mut rt, Tab::Lyrics);
    rt.update(|_, tx| tx.scroll_key_to("pref-Reset lyrics settings", 200.));
    settle(&mut rt);
    rt.click("pref-Reset lyrics settings");
    assert!(crate::lyrics::chosen(&rt.state, &song), "not asked first");
    rt.click("pref-yes");
    assert_eq!(rt.state.settings, kept);
    assert!(!crate::lyrics::chosen(&rt.state, &song));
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
    let back = format!("preferences-tab-{}", Tab::Playback as usize);
    assert_eq!(rt.presented_focus_key(), Some(back.as_str()));
}

#[test]
fn the_keyboard_goes_through_sections_then_rows_and_answers_choose_with_the_arrows() {
    let _scope = HeadlessScopeGuard::enter();
    // Wide enough for the answer beside, so no row has a mark for it.
    let mut rt = sized(1440., |s| s.settings.loudness = Loudness::Off);
    let first = format!("preferences-tab-{}", Tab::Playback as usize);
    rt.update(|_, tx| tx.focus(first, true));
    settle(&mut rt);
    press(&mut rt, Key::Down);
    assert_eq!(rt.state.preferences.tab, Tab::Sound);
    let chosen = format!("preferences-tab-{}", Tab::Sound as usize);
    assert_eq!(rt.presented_focus_key(), Some(chosen.as_str()));
    // Into the form and back out, then on: one stop for the three answers.
    press(&mut rt, Key::Right);
    assert_eq!(rt.presented_focus_key(), Some("pref-Match song volumes"));
    press(&mut rt, Key::Escape);
    assert_eq!(rt.presented_focus_key(), Some(chosen.as_str()));
    press(&mut rt, Key::Right);
    press(&mut rt, Key::Tab);
    assert_eq!(rt.presented_focus_key(), Some("pref-Even out loudness-0"));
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
    assert_eq!(rt.presented_focus_key(), Some("pref-Equalizer-0"));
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

/// Files of today's player, from before the high contrast themes became a switch
/// and the theme's accent a dot. Opening Settings changes nothing in them.
#[test]
fn saved_looks_show_as_before_and_stay_as_they_are() {
    let _scope = HeadlessScopeGuard::enter();
    own_themes(&[("Harbour", "extends = 'nord'")]);
    for (file, on, off) in [
        ("", "Theme-0 Accent-0", "High contrast"),
        (
            "colour_theme = 'high-contrast-dark'\ntheme = 'dark'",
            "High contrast",
            "Theme-0",
        ),
        (
            "colour_theme = 'high-contrast-light'\ntheme = 'light'",
            "High contrast",
            "Theme-0",
        ),
        (
            "colour_theme = 'nord'\naccent = 'teal'",
            "Theme-4 Accent-theme",
            "Accent-4 High contrast",
        ),
        (
            "colour_theme = 'nord'\naccent = 'teal'\ntheme_accent = false",
            "Theme-4 Accent-4",
            "Accent-theme",
        ),
        (
            "colour_theme = 'custom'\ncustom_theme = 'Harbour'\naccent = 'red'",
            "Theme-7 Accent-theme",
            "Accent-1 Theme-0",
        ),
        (
            "colour_theme = 'custom'\ncustom_theme = 'Gone'\naccent = 'red'",
            "Theme-0 Accent-1",
            "Theme-7",
        ),
        (
            "theme_accent = false\naccent = 'red'",
            "Theme-0 Accent-1",
            "",
        ),
    ] {
        let saved: Settings = toml::from_str(file).unwrap();
        let mut rt = window(|s| {
            s.settings = saved.clone();
            s.update_theme();
        });
        open(&mut rt, Tab::Look);
        let tree = rt.accessibility_tree();
        for (names, state) in [(on, true), (off, false)] {
            let names = names.replace("High contrast", "High_contrast");
            for name in names.split(' ').filter(|name| !name.is_empty()) {
                let key = format!("pref-{}", name.replace('_', " "));
                let node = tree
                    .nodes
                    .iter()
                    .find(|(_, node)| node.author_id() == Some(key.as_str()));
                let toggled = node.unwrap_or_else(|| panic!("{key}: {file}")).1.toggled();
                let on = format!("{toggled:?}") == "Some(True)";
                assert_eq!(on, state, "{key}: {file}");
            }
        }
        assert_eq!(rt.state.settings, saved, "{file}");
    }
}

/// The question that the page answers beside the form.
fn asked(rt: &Runtime<State>) -> &'static str {
    let tab = rt.state.preferences.tab;
    aside::asked(&rt.state, tab).expect("an answer").0
}

#[test]
fn the_answer_follows_the_keyboard_and_a_pointer_that_rests() {
    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("still-settings/Playback", true).unwrap();
    s.settings.reduce_motion = ReduceMotion::On;
    let mut rt = crate::shell::app(s).headless_runtime((1568., 980.), Env::new(true, 1.));
    rt.frame(0.);
    settle(&mut rt);
    assert_eq!(asked(&rt), "Playback");
    rt.update(|_, tx| tx.focus("pref-SponsorBlock", true));
    settle(&mut rt);
    assert_eq!(asked(&rt), "SponsorBlock");
    let answer = rt.presented("answer-SponsorBlock").expect("it is drawn").0;
    let form = rt.presented(&row("SponsorBlock")).unwrap().0;
    assert_eq!(answer[0], form[0] + form[2] + aside::BETWEEN);

    // On its way over the rows the pointer changes nothing.
    let over = |rt: &mut Runtime<State>, name: &str| {
        let [x, y, ..] = rt.presented(&row(name)).unwrap().0;
        rt.pointer_move(x + 40., y + 12.);
        rt.frame(1. / 60.);
    };
    over(&mut rt, "Skip non-music in radio");
    rt.frame(0.1);
    over(&mut rt, "Skip explicit songs");
    rt.frame(0.1);
    assert_eq!(asked(&rt), "SponsorBlock");
    rt.frame(0.1);
    rt.frame(1. / 60.);
    assert_eq!(asked(&rt), "Skip explicit songs");
    // A press asks only the row it is in.
    rt.click("pref-Crossfade");
    settle(&mut rt);
    assert_eq!(asked(&rt), "Crossfade");
    press(&mut rt, Key::Escape);
    rt.click("preferences-search");
    settle(&mut rt);
    assert_eq!(asked(&rt), "Crossfade");

    open(&mut rt, Tab::Sound);
    assert_eq!(asked(&rt), "Sound");
}

/// The theme files as the folder would hold them.
fn own_themes(files: &[(&str, &str)]) {
    let home = std::path::PathBuf::from(std::env::var_os("FEATHERPLAY_HOME").unwrap());
    assert!(home.is_absolute());
    std::fs::create_dir_all(&home).unwrap();
    let dir = tempfile::TempDir::new_in(home).unwrap();
    for (stem, text) in files {
        std::fs::write(dir.path().join(format!("{stem}.toml")), text).unwrap();
    }
    crate::ui::use_themes(crate::ui::read_themes(dir.path()).unwrap());
}

#[test]
fn own_themes_go_by_their_names_and_say_what_is_wrong_with_their_files() {
    let _scope = HeadlessScopeGuard::enter();
    own_themes(&[
        (
            "a",
            "name = 'Night harbour'\nextends = 'nord'\ntext2 = '#555555'",
        ),
        ("b", "extends = 'nord'\nmenu = 'oops'"),
        (
            "c",
            "extends = 'nord'\nmenu = '#101820'\ntoast = '#203040'\nfield = '#0A0F14'\nsidebar = '#0D1117'\ncover-empty = '#334455'\ntext3 = '#C0FFEE'",
        ),
    ]);
    let mut rt = window(|_| {});
    open(&mut rt, Tab::Look);
    let shows = |rt: &Runtime<State>, text: &str| {
        let tree = rt.accessibility_tree();
        tree.nodes.iter().any(|(_, node)| {
            [node.label(), node.value()]
                .into_iter()
                .flatten()
                .any(|said| said.contains(text))
        })
    };
    assert!(shows(&rt, "Not used: b.toml."));
    let why = "b.toml: menu: \"oops\" isn't a colour; write \"#RRGGBB\".";
    assert!(!shows(&rt, why));
    rt.click("pref-theme-why");
    settle(&mut rt);
    assert!(shows(&rt, why));

    // Two of the three have a tile.
    assert!(rt.find("pref-Theme-9").is_none());
    rt.click_by_role("radio", "Night harbour");
    settle(&mut rt);
    let p = &rt.state.settings;
    assert_eq!(p.colour_theme, ColourTheme::Custom);
    assert_eq!(p.custom_theme.as_deref(), Some("a"));
    assert!(shows(&rt, "Night harbour is a dark theme."));

    own_themes(&[(
        "a",
        "name = 'Night harbour'\nextends = 'nord'\ntext2 = '#555555'",
    )]);
    rt.update(|s, _| s.update_theme());
    settle(&mut rt);
    assert!(shows(&rt, "a.toml is hard to read in places."));
    assert!(shows(&rt, "text2 on ground: "));

    own_themes(&[("c", "name = 'Night harbour'\nextends = 'nord'")]);
    rt.update(|s, _| s.update_theme());
    settle(&mut rt);
    assert!(shows(&rt, "a.toml is gone, so the Default shows."));
    // Chosen or not, the Default one can be picked for good.
    rt.click("pref-Theme-0");
    settle(&mut rt);
    assert_eq!(rt.state.settings.colour_theme, ColourTheme::Default);
}

#[test]
fn where_no_keys_are_heard_quick_search_gives_the_command_to_copy() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(|s| s.preferences.wayland = true);
    let name = "Quick search from anywhere";
    rt.update(|s, _| search(s, s.tr(name)));
    settle(&mut rt);
    let key = format!("pref-{name}");
    assert_eq!(rt.presented_focus_key(), Some(key.as_str()));
    assert!(rt.find(&row("Global hotkeys")).is_none());
    assert!(rt.find("pref-command").is_none());
    press(&mut rt, Key::Enter);
    assert!(rt.find("pref-command").is_some());
    assert!(!rt.state.settings.quick_search);
    rt.click("pref-command-copy");
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while rt
        .state
        .toast
        .as_ref()
        .is_none_or(|(said, _)| *said != tr!("Command copied"))
    {
        assert!(std::time::Instant::now() < until, "nothing was copied");
        std::thread::yield_now();
        rt.frame(0.01);
    }
}

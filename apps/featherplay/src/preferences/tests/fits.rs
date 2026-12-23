//! What a small window and a large zoom leave in sight.

use rune::Pick;

use super::safety::{connected, to_row};
use super::*;

/// The window a player may be made as small as, at this zoom.
fn small(zoom: u8, set: impl FnOnce(&mut State)) -> Runtime<State> {
    let mut s = crate::probe::start("still-settings", true).unwrap();
    s.settings.reduce_motion = ReduceMotion::On;
    set(&mut s);
    s.settings.zoom = zoom;
    let mut rt = crate::shell::app(s).headless_runtime((480., 600.), Env::new(true, 1.));
    rt.frame(0.);
    settle(&mut rt);
    rt
}

fn at(rt: &Runtime<State>, key: &str) -> [f32; 4] {
    let there = rt.presented(key);
    there.unwrap_or_else(|| panic!("{key} is not there")).0
}

/// It lies between the head and the player bar.
fn in_sight(rt: &Runtime<State>, key: &str) -> bool {
    let ([_, y, _, h], [_, top, _, head]) = (at(rt, key), at(rt, "preferences-head"));
    y >= top + head - 0.5 && y + h <= at(rt, "player-bar")[1] + 0.5
}

#[test]
fn every_answer_is_in_its_row_and_can_be_pressed_in_every_language() {
    let _scope = HeadlessScopeGuard::enter();
    let bundled = featherplay_core::i18n::languages().iter().map(|l| l.code);
    let mut wraps = 0;
    for code in std::iter::once("en").chain(bundled) {
        for zoom in [100, 110, 150] {
            let mut rt = small(zoom, |s| {
                connected(s);
                s.settings.language = code.into();
                crate::i18n::Language::new(&s.settings);
                s.preferences.curves = vec![[5, 4, 3, 2, 1]];
            });
            let mut seen = 0;
            for section in &SECTIONS {
                rt.update(|s, _| page::go(s, section.tab));
                settle(&mut rt);
                let entries = table::all().filter(|(tab, _)| *tab == section.tab);
                for (_, e) in entries {
                    let mut keys: Vec<_> = (0..12)
                        .map(|i| format!("pref-{}-{i}", e.name))
                        .take_while(|key| rt.find(key).is_some())
                        .collect();
                    if keys.is_empty() {
                        continue;
                    }
                    if e.name == "Equalizer" {
                        keys.extend(["pref-reset-eq".into(), "pref-eq-back".into()]);
                        let [first, last] = [&keys[0], &keys[4]].map(|key| rt.find(key).unwrap().1);
                        wraps += usize::from(last > first);
                    }
                    for key in keys {
                        rt.update(|_, tx| tx.scroll_into_view(key.as_str()));
                        settle(&mut rt);
                        let what = format!("{key} in {code} at {zoom}");
                        assert!(in_sight(&rt, &key), "{what} is out of sight");
                        let ([x, y, w, h], [left, _, wide, _]) =
                            (at(&rt, &key), at(&rt, &row(e.name)));
                        assert!(
                            x >= left && x + w <= left + wide,
                            "{what}: {x} to {}, the row {left} to {}",
                            x + w,
                            left + wide
                        );
                        let pick = Pick::new().interactive(true);
                        let hit = rt
                            .core()
                            .element_at_with(x + w * 0.5, y + h * 0.5, pick)
                            .map(|hit| hit.path.as_str().to_owned());
                        assert!(hit.is_some_and(|path| path.contains(&key)), "{what}");
                        seen += 1;
                    }
                }
            }
            assert!(seen > 25, "only {seen} in {code} at {zoom}");
        }
    }
    assert!(wraps > 0, "none had too little room");
}

#[test]
fn a_word_with_two_meanings_has_the_one_of_its_setting() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(|s| {
        s.settings.language = "pt-BR".into();
        crate::i18n::Language::new(&s.settings);
    });
    for (name, words) in [
        ("Appearance", vec!["Clara"]),
        ("Even out loudness", vec!["Leve"]),
        ("Balance", vec!["E", "D"]),
    ] {
        to_row(&mut rt, name);
        let all = rt.elements();
        let inside = all.iter().filter(|e| e.path.contains(&row(name)));
        let said: Vec<_> = inside.filter_map(|e| e.text.as_deref()).collect();
        for word in words {
            assert!(said.contains(&word), "{word} for {name}: {said:?}");
        }
    }
}

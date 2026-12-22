//! Settings queries match word prefixes across the row's label, explanation,
//! choices and keywords. Music suggestions only use labels and keywords.
#[derive(Default)]
pub(super) struct Query {
    words: Vec<Vec<char>>,
}

impl Query {
    pub(super) fn new(text: &str, minimum: usize) -> Self {
        let words: Vec<Vec<char>> = text
            .split(|c| !in_word(c))
            .map(|w| w.chars().filter_map(fold).collect::<Vec<_>>())
            .filter(|w| !w.is_empty())
            .collect();
        if words.iter().map(Vec::len).sum::<usize>() < minimum {
            return Self::default();
        }
        Self { words }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    pub(super) fn matches(&self, fields: &[&str]) -> bool {
        self.words.iter().all(|prefix| {
            fields.iter().any(|text| {
                text.split(|c| !in_word(c)).any(|word| {
                    word.chars()
                        .filter_map(fold)
                        .take(prefix.len())
                        .eq(prefix.iter().copied())
                })
            })
        })
    }
}

fn fold(c: char) -> Option<char> {
    /// U+00E0–U+00FF, lower case: the base letter, or 0 to keep it.
    const LATIN_1: &[u8; 32] = b"aaaaaa\0ceeeeiiiidnooooo\0ouuuuy\0y";
    /// U+0100–U+017F: the base letter, or 0 to keep it.
    const EXTENDED_A: &[u8; 128] = b"aaaaaaccccccccddddeeeeeeeeeegggggggghhhhiiiiiiii\
ii\0\0jjkk\0lllllll\
lllnnnnnnn\0\0oooo\
oo\0\0rrrrrrssssss\
ssttttttuuuuuuuu\
uuuuwwyyyzzzzzzs";
    if ('\u{300}'..='\u{36f}').contains(&c) {
        return None;
    }
    let c = c.to_lowercase().next().unwrap_or(c);
    let base = match c as u32 {
        n @ 0xE0..=0xFF => LATIN_1[(n - 0xE0) as usize],
        n @ 0x100..=0x17F => EXTENDED_A[(n - 0x100) as usize],
        _ => 0,
    };
    Some(if base == 0 { c } else { char::from(base) })
}

/// Whether `c` is part of a word: letters, digits, and the marks on them.
fn in_word(c: char) -> bool {
    c.is_alphanumeric() || ('\u{300}'..='\u{36f}').contains(&c)
}

#[cfg(test)]
mod tests {
    use super::Query;
    use crate::preferences::related;

    #[test]
    fn settings_match_each_word_across_fields_and_ignore_case_and_accents() {
        let matches =
            |q: &str| Query::new(q, 2).matches(&["Match song volumes", "Turns louder songs down"]);
        assert!(matches("LÓUD mat"));
        assert!(!matches("song sleep"));
        assert!(!matches("atch"));
        assert!(Query::new("eclair", 2).matches(&["Éclair"]));
        assert!(Query::new("Łódź", 2).matches(&["Lo\u{301}dz"]));
        assert!(Query::new(" a ", 2).is_empty());
        assert!(!Query::new("e q", 2).is_empty());
        for (query, name) in [
            ("bluetooth", "Keep playing when the output device changes"),
            ("socks5", "Proxy"),
            ("launcher", "Quick search from anywhere"),
            ("hotkey", "Quick search from anywhere"),
        ] {
            assert!(
                Query::new(query, 3).matches(&[name, related(name)]),
                "{query}"
            );
        }
    }

    #[cfg(feature = "probe")]
    #[test]
    fn tray_settings_follow_desktop_availability_even_while_searching() {
        use crate::preferences::{search, suggestions};
        use rune::{Env, tooling::HeadlessScopeGuard};

        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("settings", true).unwrap();
        let close = s.tr("When I close the window");
        assert!(suggestions(&s, "tray").contains(&close));
        search(&mut s, "tray".to_string());
        let mut rt = crate::shell::app(s).headless_runtime((1280., 800.), Env::new(true, 1.));
        rt.frame(0.);
        rt.frame(0.5);
        let choice = "pref-When I close the window-2";
        assert!(rt.find(choice).is_some());
        rt.update(|s, _| s.desktop.has_tray = false);
        rt.frame(0.);
        rt.frame(0.5);
        assert!(
            rt.find(choice).is_none(),
            "close option still offers the missing tray"
        );
        assert!(!suggestions(&rt.state, "tray").contains(&close));
        rt.update(|s, _| search(s, s.tr("Window")));
        rt.frame(0.);
        rt.frame(0.5);
        assert!(rt.find("pref-Turn off the mini player").is_none());
        assert!(rt.find("pref-Start in the tray").is_none());
        assert!(rt.find("pref-Start minimised").is_some());
    }

    #[cfg(feature = "probe")]
    #[test]
    fn a_filtered_switch_updates_suggestions_and_the_music_link_ends_the_filter() {
        use crate::{
            Page, browse,
            preferences::{search, suggestions},
        };
        use rune::{Env, Key, KeyEvent, Mods, Runtime, tooling::HeadlessScopeGuard};

        fn replace(rt: &mut Runtime<crate::State>, command: char, query: &str) {
            for event in [
                KeyEvent {
                    key: Key::Command(command),
                    mods: Mods::CMD,
                },
                KeyEvent::from(Key::Text(query.into())),
            ] {
                rt.key(event.clone());
                rt.key_up(event);
                rt.frame(1. / 60.);
            }
            assert_eq!(rt.state.preferences.search.text, query);
        }

        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("settings", true).unwrap();
        assert!(suggestions(&s, "cr").is_empty());
        assert_eq!(suggestions(&s, "réplayg"), [s.tr("Match song volumes")]);
        if crate::preferences::supports_hotkeys() {
            assert!(suggestions(&s, "launcher").contains(&s.tr("Quick search from anywhere")));
        }
        let name = "Show settings in search suggestions";
        let query = s.tr(name);
        search(&mut s, query);
        let mut rt = crate::shell::app(s).headless_runtime((1280., 800.), Env::new(true, 1.));
        rt.frame(0.);
        rt.frame(0.5);
        rt.click_by_role("switch", &rt.state.tr(name));
        assert!(!rt.state.settings.settings_in_suggestions);
        assert!(suggestions(&rt.state, "réplayg").is_empty());

        let vocal = rt.state.tr("Vocal");
        replace(&mut rt, 'f', &vocal);
        assert!(rt.find("pref-Equalizer-3").is_some());
        replace(&mut rt, 'k', "  unmatchedquery  ");
        assert!(rt.find("pref-Prefer song versions").is_none());
        rt.click("preferences-search-music");
        assert_eq!(rt.state.page, Page::Search);
        assert_eq!(browse::query(&rt.state), Some("unmatchedquery"));
        rt.update(|s, _| s.back());
        rt.frame(0.);
        rt.frame(0.5);
        assert_eq!(rt.state.page, Page::Settings);
        assert!(rt.state.preferences.search.text.is_empty());
        assert!(rt.find("pref-Prefer song versions").is_some());
    }
}

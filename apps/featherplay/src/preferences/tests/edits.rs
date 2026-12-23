//! What is typed and not saved yet: it belongs to its field and to what it is
//! for, whatever else happens on the page.

use featherplay_controller::controller::ListenBrainzStatus;

use super::editor::Field;
use super::safety::{connected, is_there, sent, to_row};
use super::*;

const LOGIN: &str = "Proxy credentials";

fn hold(key: char) -> KeyEvent {
    KeyEvent {
        key: Key::Command(key),
        mods: Mods::CTRL,
    }
}

fn alt(key: &str) -> KeyEvent {
    KeyEvent {
        key: Key::Text(key.into()),
        mods: Mods::ALT,
    }
}

/// In the place of what stands in the field.
fn types(rt: &mut Runtime<State>, field: Field, text: &str) {
    let key = field.key();
    rt.update(|_, tx| {
        tx.scroll_key_to(key.as_str(), 200.);
        tx.focus(key.as_str(), true);
    });
    settle(rt);
    assert_eq!(rt.presented_focus_key(), Some(key.as_str()));
    press(rt, hold('a'));
    press(rt, Key::Text(text.into()));
}

fn finds(rt: &mut Runtime<State>, text: &str) {
    rt.click("preferences-search");
    settle(rt);
    press(rt, hold('a'));
    press(rt, Key::Text(text.into()));
}

fn draft(rt: &Runtime<State>, field: Field) -> &str {
    rt.state.preferences.drafts.text(field)
}

fn shown(rt: &Runtime<State>) -> String {
    format!("{:?}", rt.accessibility_tree())
}

#[test]
fn a_value_that_is_typed_stays_until_it_is_saved_or_taken_back() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(connected);
    let port = row("Port");
    to_row(&mut rt, "Port");
    types(&mut rt, Field::Port, "24680");
    for text in ["a", "mono"] {
        finds(&mut rt, text);
        assert_eq!(draft(&rt, Field::Port), "24680", "{text}");
        assert!(rt.find("pref-save-Port").is_some(), "{text}");
    }
    // It is not something that was found.
    assert_eq!(rt.state.preferences.first.get(), Some("Mono"));
    let counts = rt.state.preferences.counts.get().unwrap();
    assert_eq!(counts[Tab::Network as usize], 0);
    // Too few letters for a search go too as a section is opened.
    finds(&mut rt, "a");
    press(&mut rt, alt("2"));
    assert_eq!(rt.state.preferences.tab, Tab::Sound);
    assert_eq!(rt.state.preferences.search.text, "");
    to_row(&mut rt, "Port");
    assert_eq!(draft(&rt, Field::Port), "24680");
    finds(&mut rt, "nothing like it");
    assert!(rt.find(&port).is_some());
    rt.click("pref-save-Port");
    settle(&mut rt);
    assert_eq!(rt.state.settings.local_api_port, 24680);
    assert!(rt.find(&port).is_none(), "nothing is typed there any more");

    // As it was, it is still being typed until the field is left.
    to_row(&mut rt, "Port");
    types(&mut rt, Field::Port, "1");
    finds(&mut rt, "mono");
    types(&mut rt, Field::Port, "24680");
    assert!(rt.find(&port).is_some());
    rt.click("preferences-search");
    settle(&mut rt);
    assert!(rt.find(&port).is_none(), "it is as it is saved");

    // Escape takes it back, and so does leaving the page.
    for leaves in [false, true] {
        to_row(&mut rt, "Port");
        types(&mut rt, Field::Port, "1");
        if leaves {
            rt.update(|s, _| s.navigate(crate::Page::Home));
            settle(&mut rt);
            rt.update(|s, _| s.navigate(crate::Page::Settings));
            settle(&mut rt);
        } else {
            press(&mut rt, Key::Escape);
            // The keyboard is where it goes from a switch, also with nothing typed.
            let section = format!("preferences-tab-{}", Tab::Network as usize);
            assert_eq!(rt.presented_focus_key(), Some(section.as_str()));
            rt.update(|_, tx| tx.focus(Field::Port.key(), true));
            settle(&mut rt);
            press(&mut rt, Key::Escape);
            assert_eq!(rt.presented_focus_key(), Some(section.as_str()));
        }
        assert_ne!(draft(&rt, Field::Port), "1");
    }
    // Enter saves it, and the keyboard stays in the field.
    to_row(&mut rt, "Port");
    types(&mut rt, Field::Port, "24681");
    press(&mut rt, Key::Enter);
    assert_eq!(rt.state.settings.local_api_port, 24681);
    let field = Field::Port.key();
    assert_eq!(rt.presented_focus_key(), Some(field.as_str()));
    // Among what a search found, the value goes back first and then the search.
    finds(&mut rt, "port");
    types(&mut rt, Field::Port, "1");
    press(&mut rt, Key::Escape);
    assert_ne!(draft(&rt, Field::Port), "1");
    assert_eq!(rt.state.preferences.search.text, "port");
    assert_eq!(rt.presented_focus_key(), Some(field.as_str()));
    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.preferences.search.text, "");
    // One that nobody types in follows what is saved, and asks for no frame.
    to_row(&mut rt, "Port");
    rt.update(|s, _| s.settings.local_api_port = 13579);
    settle(&mut rt);
    assert!(shown(&rt).contains("13579"));
    let commits = rt.stats.commits;
    settle(&mut rt);
    assert_eq!(rt.stats.commits, commits, "a field at rest builds the page");

    // A colour goes with its field, as another accent is chosen.
    rt.update(|s, _| {
        s.settings.colour_theme = ColourTheme::Default;
        s.settings.accent = featherplay_store::Accent::Custom;
        s.update_theme();
    });
    to_row(&mut rt, "Accent");
    types(&mut rt, Field::Colour, "#12");
    assert_eq!(draft(&rt, Field::Colour), "#12");
    rt.click("pref-Accent-1");
    settle(&mut rt);
    finds(&mut rt, "mono");
    assert!(rt.find(&row("Accent")).is_none());
    // High contrast has an accent of its own, and that is all that is said.
    rt.update(|s, _| {
        s.settings.colour_theme = ColourTheme::HighContrastDark;
        s.settings.accent = featherplay_store::Accent::Cover;
        s.update_theme();
    });
    to_row(&mut rt, "Accent");
    assert!(shown(&rt).contains("Set by the theme"));
    assert!(!shown(&rt).contains("Grey when it has no colour"));
}

#[test]
fn a_sign_in_waits_for_its_address_and_goes_with_it() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(connected);
    let mut actions = rt.state.transport.capture_actions();
    let first = "Save the address first.";
    let form = |rt: &mut Runtime<State>| {
        to_row(rt, LOGIN);
        rt.click(&format!("pref-{LOGIN}"));
        settle(rt);
    };

    // Another address is typed and not saved, and then a password for it.
    to_row(&mut rt, "Proxy");
    types(&mut rt, Field::Proxy, "http://b.invalid:8080");
    form(&mut rt);
    assert!(shown(&rt).contains(first));
    types(&mut rt, Field::ProxyPassword, "for-b");
    press(&mut rt, Key::Enter);
    assert_eq!(sent(&mut actions), [""; 0], "it went to the other address");
    rt.click("pref-save-Proxy");
    settle(&mut rt);
    assert_eq!(sent(&mut actions).len(), 1);
    assert_eq!(rt.state.settings.proxy, "http://b.invalid:8080");
    assert!(!shown(&rt).contains(first));
    rt.click("pref-save");
    settle(&mut rt);
    let login = sent(&mut actions);
    assert_eq!(login.len(), 1);
    assert!(login[0].contains("http://b.invalid:8080"), "{login:?}");
    assert!(!login[0].contains("for-b"), "{login:?}");

    // A password that was typed for the one before.
    form(&mut rt);
    types(&mut rt, Field::ProxyPassword, "for-b");
    types(&mut rt, Field::Proxy, "http://c.invalid:8080");
    assert!(shown(&rt).contains(first));
    rt.click("pref-save-Proxy");
    settle(&mut rt);
    assert_eq!(rt.state.preferences.open, None);
    assert_eq!(draft(&rt, Field::ProxyPassword), "");
    assert_eq!(sent(&mut actions).len(), 1);
}

#[test]
fn what_is_removed_takes_its_form_along() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(connected);
    let mut actions = rt.state.transport.capture_actions();
    let brainz = "Scrobble to ListenBrainz";
    for (name, change, field, remove) in [
        (
            LOGIN,
            "pref-Proxy credentials",
            Field::ProxyPassword,
            "pref-proxy-forget",
        ),
        (
            brainz,
            "pref-brainz-change",
            Field::Token,
            "pref-brainz-disconnect",
        ),
    ] {
        to_row(&mut rt, name);
        rt.click(change);
        settle(&mut rt);
        types(&mut rt, field, "a-secret");
        // Another section and a search leave it alone.
        open(&mut rt, Tab::Sound);
        finds(&mut rt, "mono");
        assert!(rt.find(&field.key()).is_some(), "{name}");
        assert_eq!(draft(&rt, field), "a-secret");
        to_row(&mut rt, name);
        sent(&mut actions);
        rt.click(remove);
        settle(&mut rt);
        assert_eq!(rt.state.preferences.open, None, "{name}");
        assert_eq!(draft(&rt, field), "", "{name}");
        press(&mut rt, Key::Enter);
        let out = sent(&mut actions);
        assert!(!out.iter().any(|a| a.contains("Save")), "{name}: {out:?}");

        // Leaving the page is the end of it too.
        if is_there(&rt, change) {
            rt.click(change);
            settle(&mut rt);
            types(&mut rt, field, "a-secret");
            rt.update(|s, _| s.navigate(crate::Page::Home));
            settle(&mut rt);
            assert_eq!(draft(&rt, field), "", "{name}");
            rt.update(|s, _| s.navigate(crate::Page::Settings));
            settle(&mut rt);
        }
    }

    // Disconnected or connected from somewhere else.
    for (was, then) in [
        (ListenBrainzStatus::SignedIn, ListenBrainzStatus::SignedOut),
        (ListenBrainzStatus::SignedOut, ListenBrainzStatus::SignedIn),
    ] {
        rt.update(|s, _| s.preferences.services.brainz = Some(was));
        to_row(&mut rt, brainz);
        rt.click(if was == ListenBrainzStatus::SignedIn {
            "pref-brainz-change"
        } else {
            "pref-Scrobble to ListenBrainz"
        });
        settle(&mut rt);
        types(&mut rt, Field::Token, "a-secret");
        rt.update(|s, _| s.preferences.services.brainz = Some(then));
        settle(&mut rt);
        assert_eq!(rt.state.preferences.open, None);
        assert_eq!(draft(&rt, Field::Token), "");
    }
}

#[test]
fn a_saved_sign_in_is_not_shown_and_its_form_opens_where_it_was_found() {
    let _scope = HeadlessScopeGuard::enter();
    let mut rt = window(connected);
    let ask = format!("pref-{LOGIN}");
    finds(&mut rt, "ada");
    assert!(rt.find(&row(LOGIN)).is_none(), "its name is searched");
    finds(&mut rt, "saved credentials");
    assert!(!shown(&rt).contains("ada"));
    rt.click(&ask);
    settle(&mut rt);
    let user = Field::ProxyUser.key();
    assert_eq!(rt.presented_focus_key(), Some(user.as_str()));
    assert_eq!(draft(&rt, Field::ProxyUser), "ada");
    assert!(!shown(&rt).contains("ada"));
    finds(&mut rt, "mono");
    assert!(rt.find(&user).is_some(), "gone while it is being typed");
    to_row(&mut rt, LOGIN);
    rt.click("pref-cancel");

    // A password alone is a sign-in too.
    featherplay_proxy::set_custom("http://:secret@localhost:8080").unwrap();
    rt.update(|_, tx| tx.request_poll());
    settle(&mut rt);
    let tree = rt.accessibility_tree();
    let mut nodes = tree.nodes.iter().map(|(_, node)| node);
    let node = nodes.find(|n| n.author_id() == Some(ask.as_str())).unwrap();
    assert!(node.label().unwrap().starts_with("Change"));
}

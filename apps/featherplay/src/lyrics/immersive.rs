//! Immersive mode owns one native fullscreen request and one idle deadline.
use crate::{
    Page, State, controls, menus,
    ui::{Icon, hit, muted, title, transient_popup},
};
use rune::{Align, Color, El, Key, KeyEvent, Mods, Side, Tx, WakeKey, col, el};

use super::{exit_immersive, immersive, options};

const IDLE: WakeKey = WakeKey::new(u64::from_be_bytes(*b"lyr-idle"));
const DELAY: f64 = 3.;
pub(super) const TRIGGER: &str = "lyrics-immersive";
const MENU: &str = "lyrics-modes";
const REGULAR: &str = "lyrics-regular";
const KARAOKE: &str = "lyrics-karaoke";
const EXIT: &str = "lyrics-exit";

fn selected(s: &State) -> &'static str {
    let l = &s.lyrics;
    let karaoke = if l.immersive {
        l.karaoke
    } else {
        l.resume_karaoke
    };
    if karaoke && l.karaoke_ready() {
        KARAOKE
    } else {
        REGULAR
    }
}

pub(super) fn open(s: &mut State, tx: &mut Tx) {
    s.lyrics.menu = false;
    s.lyrics.modes_open = true;
    if tx.focus_visible() {
        tx.focus(selected(s), true);
    } else if !immersive(s) && !s.lyrics.karaoke_ready() {
        // After a pointer open, Down towards unavailable Karaoke then Enter
        // must not accidentally activate the only enabled choice.
        tx.focus(MENU, false);
    }
}

fn close(s: &mut State) {
    s.lyrics.modes_open = false;
}

fn choose(s: &mut State, key: &str, tx: &mut Tx) {
    if key == KARAOKE && !s.lyrics.karaoke_ready() {
        return;
    }
    close(s);
    if key == EXIT {
        exit_immersive(s);
    } else {
        let l = &mut s.lyrics;
        if l.karaoke != (key == KARAOKE) {
            l.karaoke = key == KARAOKE;
            l.follow.reset();
        }
        l.immersive = true;
        l.menu = false;
    }
    // The trigger moves between the stage and the fullscreen header.
    if tx.focus_visible() {
        tx.focus(TRIGGER, true);
    }
}

pub(super) fn toggle(s: &mut State, tx: &mut Tx) {
    choose(s, if immersive(s) { EXIT } else { selected(s) }, tx);
}

fn menu_key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    if !event.mods.is_empty() {
        return false;
    }
    let rows: &[&str] = match (s.lyrics.karaoke_ready(), immersive(s)) {
        (true, true) => &[REGULAR, KARAOKE, EXIT],
        (false, true) => &[REGULAR, EXIT],
        (true, false) => &[REGULAR, KARAOKE],
        (false, false) => &[REGULAR],
    };
    let current = rows
        .iter()
        .position(|&key| Some(key) == tx.focused())
        .unwrap_or(0);
    let next = match event.key {
        Key::Home => 0,
        Key::End => rows.len() - 1,
        Key::Down if rows.len() == 1 => return true,
        Key::Down => (current + 1) % rows.len(),
        Key::Up => (current + rows.len() - 1) % rows.len(),
        _ => return false,
    };
    tx.focus(rows[next], true);
    true
}

pub(super) fn menu(s: &State) -> El {
    let t = &s.theme;
    let mut panel = transient_popup(close)
        .key(MENU)
        .role("menu")
        .label(s.tr("Immersive mode menu"))
        .w(320.)
        .padding(8.)
        .gap(4.)
        .fill(t.raised)
        .radius(12.)
        .border(1., t.border)
        .shadow(8., 20., Color::BLACK.alpha(if t.dark { 0.6 } else { 0.2 }))
        .anchored_fit(TRIGGER, Side::Bottom, Align::End, 8.)
        .focus_return(TRIGGER)
        .focusable(true)
        .tab_index(-1)
        .hit()
        .on_key(menu_key);
    let ready = s.lyrics.karaoke_ready();
    for (key, icon, name, detail) in [
        (
            REGULAR,
            Icon::Immersive,
            "Regular full screen",
            "The cover, and all the lines",
        ),
        (
            KARAOKE,
            Icon::Lyrics,
            "Karaoke",
            if ready {
                "The line sung large, the next one below, no cover"
            } else {
                "Needs synced lyrics"
            },
        ),
        (
            EXIT,
            Icon::ExitImmersive,
            "Exit immersive mode",
            "Back to the window",
        ),
    ] {
        if key == EXIT {
            if !immersive(s) {
                break;
            }
            panel = panel.child(el().w_full().h(1.).fill(t.border));
        }
        let name = s.tr(name);
        let detail = s.tr(detail);
        let mut item = hit(t, key, &name)
            .description(&detail)
            .w_full()
            .px(10.)
            .py(8.)
            .gap(10.)
            .child(icon.element(20., t.text))
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .child(title(t, &name, 14.).wrap())
                    .child(muted(t, &detail).wrap()),
            );
        if key == selected(s) {
            item = item
                .fill(t.selected())
                .a11y_selected(true)
                .autofocus()
                .child(Icon::Check.element(18., t.accent));
        }
        if key == KARAOKE && !ready {
            item = item.disabled(true).opacity(0.55);
        }
        panel = panel.child(item.on_press(move |s: &mut State, tx: &mut Tx| choose(s, key, tx)));
    }
    let panel = crate::frosted::Surface::Popover.apply(s, panel);
    crate::ui::motion::menu(panel, s.wheel.reduced.get())
}

#[derive(Default, Clone, Copy, PartialEq)]
pub(super) enum Controls {
    #[default]
    Windowed,
    Held,
    Until(f64),
    Hidden,
}

pub(crate) fn controls_visible(s: &State) -> bool {
    !immersive(s) || s.lyrics.controls != Controls::Hidden
}

// Navigation, sign-out and tray actions can leave immersive mode without
// passing through a button handler. Apply both transitions here.
pub(crate) fn poll_immersive(s: &mut State, tx: &mut Tx) -> bool {
    let before = s.lyrics.controls;
    if s.desktop.hidden {
        exit_immersive(s);
    }
    if s.lyrics.modes_open {
        if !immersive(s) && !super::showing(s) {
            close(s);
        } else if tx.focused() == Some(KARAOKE) && !s.lyrics.karaoke_ready() {
            tx.focus(REGULAR, true);
        }
    }
    if !immersive(s) {
        if before == Controls::Windowed {
            return false;
        }
        tx.set_full_screen(false);
        tx.cancel_wake(IDLE);
        s.lyrics.controls = Controls::Windowed;
        return true;
    }
    if before == Controls::Windowed {
        tx.set_full_screen(true);
    }
    let hold = s.lyrics.modes_open
        || s.lyrics.menu
        || s.lyrics.picker.open
        || s.lyrics.taps.is_some()
        || s.confirm_close
        || menus::visible(s)
        || controls::busy(s)
        || tx.system_screen_reader()
        || (tx.focus_visible() && tx.focused().is_some());
    s.lyrics.controls = if hold {
        Controls::Held
    } else {
        match before {
            Controls::Windowed | Controls::Held => Controls::Until(tx.clock() + DELAY),
            Controls::Until(end) if tx.clock() >= end => Controls::Hidden,
            other => other,
        }
    };
    match s.lyrics.controls {
        Controls::Until(end) => tx.wake_at_key(IDLE, end),
        _ if matches!(before, Controls::Until(_)) => tx.cancel_wake(IDLE),
        _ => {}
    }
    (before == Controls::Hidden) != (s.lyrics.controls == Controls::Hidden)
}

fn reveal(s: &mut State, tx: &mut Tx) {
    if immersive(s) && s.lyrics.controls != Controls::Windowed {
        s.lyrics.controls = Controls::Until(tx.clock() + DELAY);
    }
}

pub(crate) fn immersive_surface(s: &State, root: El, width: f32, height: f32) -> El {
    let root = root.on_pointer_move_local(|s: &mut State, _, tx| {
        if s.wheel.held() {
            tx.live_only();
            return;
        }
        if controls_visible(s) {
            tx.live_only();
        }
        reveal(s, tx);
    });
    if controls_visible(s) {
        return root;
    }
    // The first tap wakes the controls without also seeking to a lyric.
    root.child(
        el().key("lyrics-reveal")
            .absolute(0., 0.)
            .size(width, height)
            .hit()
            .wheel_passes_below()
            .on_press(reveal),
    )
}

pub(crate) fn immersive_key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    if !s.settings.lyrics
        || controls::busy(s)
        || (s.page != Page::Lyrics && !crate::queue::side_lyrics(s))
    {
        return false;
    }
    if s.lyrics.picker.open {
        if event.key == Key::Escape && event.mods.is_empty() {
            if !tx.key_repeat() {
                options::dismiss(s, tx);
            }
            return true;
        }
        return false;
    }
    if !s.lyrics.menu && !tx.text_focused() && options::size_key(s, event, tx) {
        return true;
    }
    if s.page != Page::Lyrics {
        return false;
    }
    if s.lyrics.taps.is_some()
        && event.key == Key::Enter
        && event.mods.is_empty()
        && tx.focused().is_none()
    {
        if !tx.key_repeat()
            && let Some(i) = s.lyrics.next_sung(s.lyrics.active(s.position_ms))
        {
            super::press_line(s, i);
        }
        return true;
    }
    if event.key == Key::Escape && event.mods.is_empty() {
        if tx.key_repeat() {
            return true;
        }
        if s.lyrics.menu {
            s.lyrics.menu = false;
            tx.focus("lyrics-menu", true);
        } else if s.lyrics.taps.is_some() {
            super::finish_taps(s);
            tx.focus("lyrics-menu", true);
        } else if exit_immersive(s) {
            tx.focus(TRIGGER, true);
        } else {
            return false;
        }
        return true;
    }
    if event.key == Key::Tab
        && !controls_visible(s)
        && matches!(event.mods, Mods::NONE | Mods::SHIFT)
    {
        reveal(s, tx);
        tx.focus(TRIGGER, true);
        return true;
    }
    false
}

#[cfg(all(test, feature = "probe"))]
mod tests {
    use super::*;
    use rune::{Env, Runtime, el::FullScreenRequest::Set, tooling::HeadlessScopeGuard};

    fn stage(size: (f32, f32)) -> Runtime<State> {
        let mut s = crate::probe::start("lyrics", true).unwrap();
        crate::lyrics::motion::long_sheet(&mut s);
        let mut rt = crate::shell::app(s).headless_runtime(size, Env::new(true, 1.));
        rt.frame(0.);
        rt
    }

    fn lyrics() -> Runtime<State> {
        let mut rt = stage((1280., 800.));
        rt.click(TRIGGER);
        rt.click(REGULAR);
        assert_eq!(rt.take_full_screen_request(), Some(Set(true)));
        rt
    }

    fn press(rt: &mut Runtime<State>, key: Key) {
        rt.key(key.clone().into());
        rt.key_up(key.into());
        rt.frame(0.01);
    }

    #[test]
    fn switching_modes_keeps_the_window_fullscreen_and_exit_restores_the_trigger() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = stage((860., 680.));
        rt.click(TRIGGER);
        assert_eq!(rt.take_full_screen_request(), None);
        assert!(rt.find(EXIT).is_none());
        press(&mut rt, Key::Down);
        assert_eq!(rt.presented_focus_key(), Some(KARAOKE));
        press(&mut rt, Key::Enter);
        assert_eq!(rt.take_full_screen_request(), Some(Set(true)));
        assert!(rt.state.lyrics.karaoke);
        assert_eq!(rt.presented_focus_key(), Some(TRIGGER));
        rt.click(TRIGGER);
        rt.frame(4.);
        assert!(rt.find("player-bar").is_some());
        rt.click_by_role_in("lyrics-modes", "button", "Regular full screen");
        assert!(!rt.state.lyrics.karaoke);
        assert!(immersive(&rt.state));
        assert_eq!(rt.take_full_screen_request(), None);
        rt.click(TRIGGER);
        rt.click(KARAOKE);
        assert_eq!(rt.take_full_screen_request(), None);
        rt.click(TRIGGER);
        press(&mut rt, Key::End);
        assert_eq!(rt.presented_focus_key(), Some(EXIT));
        press(&mut rt, Key::Enter);
        assert_eq!(rt.take_full_screen_request(), Some(Set(false)));
        assert_eq!(rt.presented_focus_key(), Some(TRIGGER));
        rt.click("lyrics-menu");
        rt.click("lyrics-immersive-toggle");
        assert!(rt.state.lyrics.karaoke);
        assert_eq!(rt.take_full_screen_request(), Some(Set(true)));
    }

    #[test]
    fn losing_sync_moves_focus_off_karaoke_and_escape_closes_only_the_chooser() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = stage((1100., 760.));
        rt.click(TRIGGER);
        rt.click(REGULAR);
        assert_eq!(rt.take_full_screen_request(), Some(Set(true)));
        rt.click(TRIGGER);
        press(&mut rt, Key::Tab);
        assert_eq!(rt.presented_focus_key(), Some(KARAOKE));
        rt.update(|s, _| {
            let mut plain = crate::lyrics::Sheet::default();
            plain.plain.push("Untimed".into());
            crate::lyrics::install(s, plain.into(), true);
        });
        rt.frame(0.);
        assert_eq!(rt.presented_focus_key(), Some(REGULAR));
        press(&mut rt, Key::Tab);
        assert_eq!(rt.presented_focus_key(), Some(EXIT));
        press(&mut rt, Key::Escape);
        assert!(rt.find("lyrics-modes").is_none());
        assert_eq!(rt.presented_focus_key(), Some(TRIGGER));
        assert_eq!(rt.take_full_screen_request(), None);
        press(&mut rt, Key::Escape);
        assert_eq!(rt.take_full_screen_request(), Some(Set(false)));
        rt.click(TRIGGER);
        press(&mut rt, Key::Down);
        press(&mut rt, Key::Enter);
        assert!(rt.find(MENU).is_some());
        assert_eq!(rt.take_full_screen_request(), None);
    }

    #[test]
    fn idle_hides_controls_and_pointer_or_tab_recovers_them() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = lyrics();
        rt.frame(2.9);
        assert!(rt.find("player-bar").is_some());
        rt.frame(0.2);
        assert!(rt.find("player-bar").is_none());
        assert!(rt.find("lyrics-immersive").is_none());
        let list = crate::lyrics::motion::LIST;
        let before = rt.scroll_offset_f64(list).unwrap().1;
        let (x, y) = rt.find(list).unwrap();
        rt.wheel_event(
            rune::WheelEvent::new(0., -60.)
                .notch(true)
                .ticks(Some(-1.))
                .at(x, y),
        );
        rt.frame(0.);
        rt.frame(0.19);
        let moved = rt.scroll_offset_f64(list).unwrap().1 - before;
        assert!((moved - 60.).abs() < 0.1, "idle lyrics moved {moved}");
        rt.pointer_move(x + 3., y);
        rt.frame(0.01);
        assert!(rt.find("player-bar").is_none());
        rt.pointer_move(x + 4., y);
        rt.frame(0.01);
        assert!(rt.find("player-bar").is_some());

        rt.frame(3.1);
        assert!(rt.find("lyrics-reveal").is_some());
        let position = rt.state.position_ms;
        rt.pointer_down(640., 400.);
        rt.pointer_up(640., 400.);
        rt.frame(0.01);
        assert!(rt.find("lyrics-menu").is_some());
        assert_eq!(rt.state.position_ms, position);

        rt.frame(3.1);
        assert!(rt.find("player-bar").is_none());
        press(&mut rt, Key::Tab);
        rt.frame(3.1);
        assert!(rt.find("player-bar").is_some());
        assert_eq!(rt.presented_focus_key(), Some("lyrics-immersive"));
        assert_eq!(rt.take_full_screen_request(), None);
    }

    #[test]
    fn menu_holds_controls_and_escape_unwinds_one_level_at_a_time() {
        let _scope = HeadlessScopeGuard::enter();
        let mut rt = lyrics();
        rt.click("lyrics-menu");
        rt.frame(4.);
        assert!(rt.find("lyrics-settings").is_some());
        assert!(rt.find("player-bar").is_some());
        press(&mut rt, Key::Escape);
        assert!(rt.find("lyrics-settings").is_none());
        assert_eq!(rt.presented_focus_key(), Some("lyrics-menu"));
        assert_eq!(rt.take_full_screen_request(), None);
        press(&mut rt, Key::Escape);
        assert_eq!(rt.state.page, Page::Lyrics);
        assert_eq!(rt.take_full_screen_request(), Some(Set(false)));
        assert_eq!(rt.presented_focus_key(), Some("lyrics-immersive"));

        rt.click("lyrics-immersive");
        rt.click(REGULAR);
        assert_eq!(rt.take_full_screen_request(), Some(Set(true)));
        rt.state.desktop.hidden = true;
        rt.frame(0.01);
        assert!(!immersive(&rt.state));
        assert_eq!(rt.take_full_screen_request(), Some(Set(false)));
    }
}
